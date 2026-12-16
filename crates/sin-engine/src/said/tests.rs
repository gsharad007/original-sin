use std::io::Cursor;

use exif::experimental::Writer;
use exif::{Field, Rational};
use proptest::prelude::*;

use super::*;

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 2).expect("short");
    [&[0xFF, marker][..], &length.to_be_bytes(), payload].concat()
}

fn packet(body: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" {body}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

fn xmp_segment(body: &str) -> Vec<u8> {
    segment(0xE1, &[&b"http://ns.adobe.com/xap/1.0/\0"[..], packet(body).as_bytes()].concat())
}

/// An IPTC record of `(dataset, value)` in record 2, after `charset`.
fn record(charset: Option<&[u8]>, fields: &[(u8, &[u8])]) -> Vec<u8> {
    let one = |number: u8, dataset: u8, value: &[u8]| {
        let length = u16::try_from(value.len()).expect("short").to_be_bytes();
        [&[0x1C, number, dataset][..], &length, value].concat()
    };
    let head = charset.map(|c| one(1, 90, c)).unwrap_or_default();
    [head, fields.iter().flat_map(|(d, v)| one(2, *d, v)).collect()].concat()
}

fn photoshop_segment(record: &[u8]) -> Vec<u8> {
    let size = u32::try_from(record.len()).expect("short").to_be_bytes();
    let other = [&b"8BIM\x03\xed\x00\x00"[..], &4u32.to_be_bytes(), b"abcd"].concat();
    let iptc = [&b"8BIM\x04\x04\x00\x00"[..], &size, record].concat();
    segment(0xED, &[&b"Photoshop 3.0\0"[..], &other, &iptc].concat())
}

fn tiff(fields: &[Field]) -> Vec<u8> {
    let mut writer = Writer::new();
    for field in fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, true).expect("written");
    tiff.into_inner()
}

fn exif_segment(fields: &[Field]) -> Vec<u8> {
    segment(0xE1, &[&b"Exif\0\0"[..], &tiff(fields)].concat())
}

fn field(number: u16, value: Value) -> Field {
    Field { tag: Tag(Context::Tiff, number), ifd_num: In::PRIMARY, value }
}

fn wide(text: &str) -> Value {
    Value::Byte(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}

fn jpeg(segments: &[Vec<u8>]) -> Vec<u8> {
    let scan = [&[0xFF, 0xDA, 0x00, 0x02][..], &[1, 2, 3], &[0xFF, 0xD9]].concat();
    [vec![0xFF, 0xD8], segments.concat(), scan].concat()
}

fn read(bytes: &[u8]) -> Option<Box<Said>> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok();
    said(bytes, exif.as_ref())
}

#[test]
fn a_jpegs_packet_comes_first_and_its_iptc_and_exif_fill_the_rest() {
    let windows = exif_segment(&[field(0x4746, Value::Short(vec![2])), field(0x9C9E, wide("x"))]);
    let xmp = xmp_segment(
        r#"xmp:Rating="4"><dc:subject><rdf:Bag><rdf:li>Paris</rdf:li></rdf:Bag></dc:subject>"#,
    );
    let iptc = photoshop_segment(&record(None, &[(25, b"beach"), (120, b"At the sea")]));
    let mut photo = jpeg(&[windows, xmp, iptc]);
    let gain_map = jpeg(&[xmp_segment(r#"xmp:Rating="1" dc:description="hidden">"#)]);
    photo.extend(gain_map);
    let said = read(&photo).expect("said");
    assert_eq!(said.stars, 4, "the packet's stars, not Windows' nor the gain map's");
    assert_eq!(said.tags, ["Paris", "beach", "x"]);
    assert_eq!(said.caption.as_deref(), Some("At the sea"));
}

#[test]
fn picasa_iptc_reads_as_latin_1_unless_it_is_utf_8() {
    let latin = record(None, &[(25, b"Caf\xe9"), (80, b"Ann"), (80, b"Bob"), (116, b"(c) Ann")]);
    let said = read(&jpeg(&[photoshop_segment(&latin)])).expect("said");
    assert_eq!(said.tags, ["Caf\u{e9}"]);
    assert_eq!(said.creator.as_deref(), Some("Ann; Bob"));
    assert_eq!(said.copyright.as_deref(), Some("(c) Ann"));
    let utf8 = record(Some(b"\x1b%G"), &[(25, "Zo\u{eb}".as_bytes()), (25, b"bad \xff")]);
    let said = read(&jpeg(&[photoshop_segment(&utf8)])).expect("said");
    assert_eq!(said.tags, ["Zo\u{eb}", "bad \u{fffd}"]);
}

#[test]
fn windows_xp_tags_and_the_camera_owners_name_are_said() {
    let fields = [
        field(0x4746, Value::Short(vec![9])),
        field(0x9C9E, wide("dog; cat;;")),
        field(0x9C9B, wide("Title")),
        field(0x013B, Value::Ascii(vec![b"Owner".to_vec()])),
        field(0x8298, Value::Ascii(vec![b"(c) Owner".to_vec()])),
    ];
    let said = read(&jpeg(&[exif_segment(&fields)])).expect("said");
    assert_eq!(said.stars, 5, "more stars than five are five");
    assert_eq!(said.tags, ["dog", "cat"]);
    assert_eq!(said.caption.as_deref(), Some("Title"), "the title when there is no comment");
    assert_eq!(said.creator.as_deref(), Some("Owner"));
    assert_eq!(said.copyright.as_deref(), Some("(c) Owner"));
}

#[test]
fn a_tiffs_iptc_tag_and_packets_in_other_files_are_found() {
    let iptc = record(None, &[(25, b"raw")]);
    let little = tiff(&[field(0x83BB, Value::Undefined(iptc.clone(), 0))]);
    assert_eq!(read(&little).expect("said").tags, ["raw"]);
    let mut padded = iptc;
    padded.resize(padded.len().next_multiple_of(4), 0);
    let words = padded.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
    assert_eq!(read(&tiff(&[field(0x83BB, Value::Long(words))])).expect("said").tags, ["raw"]);
    let lightroom = packet(r#"xmp:Rating="2">"#).into_bytes();
    let dng = tiff(&[
        field(700, Value::Byte(lightroom.clone())),
        field(0x0110, Value::Ascii(vec![b"Cam".to_vec()])),
    ]);
    assert_eq!(read(&dng).expect("said").stars, 2, "a TIFF's packet is in its tag 700");
    let elsewhere =
        [tiff(&[field(0x0110, Value::Ascii(vec![b"Cam".to_vec()]))]), lightroom].concat();
    assert_eq!(read(&elsewhere), None, "a TIFF's packet is nowhere else");
    let heic = [&b"....ftypheic....mdat"[..], packet(r#"xmp:Rating="3">"#).as_bytes()].concat();
    assert_eq!(read(&heic).expect("said").stars, 3);
}

#[test]
fn a_photo_saying_nothing_says_nothing() {
    let blank = exif_segment(&[
        field(0x013B, Value::Ascii(vec![b"     ".to_vec()])),
        field(0x0110, Value::Ascii(vec![b"Camera".to_vec()])),
        field(0x011A, Value::Rational(vec![Rational { num: 72, denom: 1 }])),
    ]);
    assert_eq!(read(&jpeg(&[blank])), None);
    let stand_ins = exif_segment(&[
        field(0x013B, Value::Ascii(vec![b"unknown".to_vec()])),
        field(0x8298, Value::Ascii(vec![b"Copyright".to_vec()])),
    ]);
    assert_eq!(read(&jpeg(&[stand_ins])), None, "a stand-in is no name");
    assert_eq!(read(b"not a photo"), None);
    assert_eq!(read(&jpeg(&[segment(0xED, b"Photoshop 3.0\08BIM")])), None);
    let long_iptc = [&[0x1C, 2, 25, 0x80, 0x04][..], &[0, 0, 0, 1], b"x"].concat();
    assert_eq!(read(&jpeg(&[photoshop_segment(&long_iptc)])), None, "extended lengths are skipped");
}

proptest! {
    #[test]
    fn broken_jpegs_never_break_the_reading(tail in prop::collection::vec(any::<u8>(), 0..300)) {
        let bytes = [&[0xFF, 0xD8][..], &tail].concat();
        drop(said(&bytes, None));
        let mut marked = vec![0xFF, 0xD8, 0xFF, 0xED];
        marked.extend(&tail);
        drop(said(&marked, None));
    }
}
