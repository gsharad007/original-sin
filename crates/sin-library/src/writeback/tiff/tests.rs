use sin_catalog::Meta;

use crate::export::Format;
use crate::writeback::rewrite as write;
use crate::writeback::tests::{picture, pixels, said, starred};

fn captioned(words: usize) -> Meta {
    Meta { caption: Some(vec!["tide"; words].join(" ")), ..starred() }
}

fn packets(bytes: &[u8]) -> usize {
    bytes.windows(10).filter(|window| window == b"<x:xmpmeta").count()
}

#[test]
fn a_tiff_gains_a_packet_without_moving_its_picture() {
    let tiff = picture(Format::Tiff);
    let written = write(&tiff, &starred()).expect("written").expect("changed");
    assert_eq!(pixels(&written), pixels(&tiff));
    assert_eq!(said(&written).caption.as_deref(), Some("Low tide"));
    assert_eq!(written[..4], tiff[..4]);
    assert_ne!(written[4..8], tiff[4..8], "the header points to the new directory");
    assert_eq!(written[8..tiff.len()], tiff[8..]);
    assert_eq!(write(&written, &starred()), Ok(None), "nothing new to say");
}

#[test]
fn a_longer_packet_fits_in_the_room_left_then_moves_to_the_end() {
    let tiff = write(&picture(Format::Tiff), &starred()).expect("written").expect("changed");
    let longer = write(&tiff, &captioned(100)).expect("written").expect("changed");
    assert_eq!(longer.len(), tiff.len(), "written where it was");
    assert_eq!(said(&longer).caption.map(|c| c.len()), Some(499));
    let longest = write(&longer, &captioned(1000)).expect("written").expect("changed");
    assert!(longest.len() > longer.len());
    assert_eq!(said(&longest).caption.map(|c| c.len()), Some(4999));
    assert_eq!(packets(&longest), 1, "the old one blanked");
    assert_eq!(pixels(&longest), pixels(&tiff));
}

/// A two-pixel grey TIFF, big end first, by hand, with `more` entries.
fn motorola(more: &[(u16, u16, u32)]) -> Vec<u8> {
    let entry = |&(tag, kind, value): &(u16, u16, u32)| {
        let value = if kind == 3 { value << 16 } else { value };
        [&tag.to_be_bytes()[..], &kind.to_be_bytes(), &1_u32.to_be_bytes(), &value.to_be_bytes()]
            .concat()
    };
    let mut entries = vec![(256, 3, 2), (257, 3, 1), (258, 3, 8), (259, 3, 1), (262, 3, 1)];
    entries.extend([(273, 4, 8), (278, 3, 1), (279, 4, 2)]);
    entries.extend_from_slice(more);
    let mut tiff = b"MM\0*\0\0\0\x0A".to_vec();
    tiff.extend_from_slice(&[40, 200]);
    tiff.extend_from_slice(&u16::try_from(entries.len()).expect("count").to_be_bytes());
    tiff.extend(entries.iter().flat_map(entry));
    tiff.extend_from_slice(&[0; 4]);
    tiff
}

#[test]
fn big_end_first_files_are_written_too_and_odd_packets_refused() {
    let tiff = motorola(&[]);
    assert_eq!(pixels(&tiff), [40, 40, 40, 200, 200, 200]);
    let written = write(&tiff, &starred()).expect("written").expect("changed");
    assert_eq!(pixels(&written), pixels(&tiff));
    assert_eq!(said(&written).rating, starred().rating);
    let odd = motorola(&[(700, 3, 1)]);
    assert!(write(&odd, &starred()).is_err(), "a packet that is not bytes");
    assert!(write(&tiff[..20], &starred()).is_err(), "cut short");
}
