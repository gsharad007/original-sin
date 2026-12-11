use std::io::Cursor;

use exif::Field;

use super::*;

pub(crate) const ID: &str = "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F";

/// An Apple maker note as an iPhone lays one out, big-endian or not: a
/// few numbers, then the content identifier stored after the directory.
pub(crate) fn note(id: &str, big: bool) -> Vec<u8> {
    let u16_of = |n: u16| if big { n.to_be_bytes() } else { n.to_le_bytes() };
    let u32_of = |n: u32| if big { n.to_be_bytes() } else { n.to_le_bytes() };
    let text = [id.as_bytes(), b"\0"].concat();
    let length = u32::try_from(text.len()).expect("short");
    let after = u32::try_from(DIRECTORY + 2 + 12 * 3 + 4).expect("small");
    let entries =
        [(0x0001, 9, 1, 14), (0x000a, 9, 1, 3), (CONTENT_IDENTIFIER, ASCII, length, after)];
    let directory: Vec<u8> = entries
        .iter()
        .flat_map(|&(tag, kind, count, value)| {
            [&u16_of(tag)[..], &u16_of(kind), &u32_of(count), &u32_of(value)].concat()
        })
        .collect();
    let order: &[u8] = if big { b"MM" } else { b"II" };
    [HEADER, &[0, 1], order, &u16_of(3), &directory, &[0; 4], &text].concat()
}

/// A JPEG whose Exif holds this maker note.
pub(crate) fn jpeg_with(note: &[u8]) -> Vec<u8> {
    let ascii = |text: &str| Value::Ascii(vec![text.as_bytes().to_vec()]);
    let make = Field { tag: Tag::Make, ifd_num: In::PRIMARY, value: ascii("Apple") };
    let undefined = Value::Undefined(note.to_vec(), 0);
    let maker = Field { tag: Tag::MakerNote, ifd_num: In::PRIMARY, value: undefined };
    let mut writer = exif::experimental::Writer::new();
    writer.push_field(&make);
    writer.push_field(&maker);
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).expect("exif");
    let payload = [b"Exif\0\0".as_slice(), &tiff.into_inner()].concat();
    let length = u16::try_from(payload.len() + 2).expect("small").to_be_bytes();
    [&[0xFF, 0xD8, 0xFF, 0xE1][..], &length, &payload, &[0xFF, 0xD9]].concat()
}

#[test]
fn an_iphones_maker_note_gives_its_live_photo_identifier() {
    let id = LiveId::parse(ID);
    assert!(id.is_some());
    assert_eq!(content_identifier(&note(ID, true)), id);
    assert_eq!(content_identifier(&note(ID, false)), id, "little-endian");
    let exif = crate::probe::read_exif(&jpeg_with(&note(ID, true))).expect("exif");
    assert_eq!(live_id(&exif), id, "through the Exif of a JPEG");
}

#[test]
fn other_notes_and_broken_ones_give_nothing() {
    let whole = note(ID, true);
    assert_eq!(content_identifier(b"Nikon\0\x02\x10\0\0MM\0*"), None, "another maker's");
    assert_eq!(content_identifier(&[HEADER, &[0, 1], b"XX"].concat()), None, "no byte order");
    for cut in [0, 13, DIRECTORY + 1, DIRECTORY + 30, whole.len() - 5] {
        assert_eq!(content_identifier(&whole[..cut]), None, "cut at {cut}");
    }
    let entry = DIRECTORY + 2 + 12 * 2;
    let mut numeric = whole.clone();
    numeric[entry + 2..entry + 4].copy_from_slice(&7u16.to_be_bytes());
    assert_eq!(content_identifier(&numeric), None, "not text");
    let mut far = whole;
    far[entry + 8..entry + 12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(content_identifier(&far), None, "pointing past the end");
    assert_eq!(content_identifier(&note("not a uuid", true)), None);
    let exif = crate::probe::read_exif(&jpeg_with(b"Canon")).expect("exif");
    assert_eq!(live_id(&exif), None);
}
