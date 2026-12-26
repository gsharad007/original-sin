use super::*;
use crate::camera::tests::doubled;
use crate::fixture::{Tiff, Value};
use crate::scene::{BAYER, LONG, WIDE, readings};
use sin_cast::SaturatingFrom;

/// Covered columns at the left of the sensor.
pub(crate) const EDGE: usize = 16;

/// The scene at fourteen bits, with covered columns.
pub(crate) fn sensor() -> Vec<u16> {
    readings(BAYER, (2048.0, 16_383.0), EDGE)
}

pub(crate) fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let length = u32::saturating_from(body.len() + 8);
    [&length.to_be_bytes()[..], &kind, body].concat()
}

/// What the file says of a coded picture: its size, a tile's, then its
/// bits, planes and coding, and how long the list of lengths is.
pub(crate) struct CodedHeader {
    pub size: (u32, u32),
    pub tile: (u32, u32),
    pub marks: [u8; 3],
    pub lengths: u32,
}

impl CodedHeader {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let words = [0, 0, self.size.0, self.size.1, self.tile.0, self.tile.1];
        let head = words.iter().flat_map(|word| word.to_be_bytes()).chain(self.marks).chain([0]);
        head.chain(self.lengths.to_be_bytes()).collect()
    }
}

/// A TIFF of these tags.
fn tiff_of(tags: &[(u16, Value)]) -> Vec<u8> {
    let mut file = Tiff::new(false);
    let main = file.directory(tags, 0);
    file.finished(main)
}

/// What the camera says of the photo: which way up it was, and which part of the
/// sensor saw light.
fn facts() -> Vec<u8> {
    let short = |v: usize| u16::saturating_from(v);
    let lit = [EDGE, 0, WIDE + EDGE - 1, LONG - 1].map(short);
    let info = [vec![0; 5], lit.to_vec()].concat();
    let main = [(271, Value::Text("Canon Inc".into())), (274, Value::Shorts(vec![1]))];
    let taken = Value::Text("2024:05:06 07:08:09".into());
    let size =
        [(40962, short(WIDE)), (40963, short(LONG))].map(|(tag, v)| (tag, Value::Shorts(vec![v])));
    let [across, down] = size;
    let place = Value::Longs(vec![52, 1, 30, 1, 0, 1]);
    let parts = [
        boxed(*b"CMT1", &tiff_of(&main)),
        boxed(*b"CMT2", &tiff_of(&[(36867, taken), across, down])),
        boxed(*b"CMT3", &tiff_of(&[(0xe0, Value::Shorts(info))])),
        boxed(*b"CMT4", &tiff_of(&[(2, place)])),
    ];
    boxed(*b"uuid", &[&CANON[..], &parts.concat()].concat())
}

/// A track of a picture: how it is coded, if Canon's own way, and where
/// its data is.
fn track(header: Option<&CodedHeader>, start: usize, length: usize) -> Vec<u8> {
    let coded = header.map_or_else(Vec::new, |header| boxed(*b"CMP1", &header.bytes()));
    let picture = boxed(*b"CRAW", &[&[0; 82][..], &coded].concat());
    let long = |v: usize| u32::saturating_from(v).to_be_bytes();
    let table = [
        boxed(*b"stsd", &[&[0; 8][..], &picture].concat()),
        boxed(*b"stsz", &[&[0; 12][..], &long(length)].concat()),
        boxed(*b"co64", &[&[0; 12][..], &long(start)].concat()),
    ];
    let nested = [*b"stbl", *b"minf", *b"mdia", *b"trak"];
    nested.into_iter().fold(table.concat(), |body, kind| boxed(kind, &body))
}

/// A CR3 of one coded picture, after a small one that is a JPEG.
pub(crate) fn cr3(header: &CodedHeader, data: &[u8]) -> Vec<u8> {
    let kind = boxed(*b"ftyp", b"crx \0\0\0\x01crx isom");
    let moov = |start: usize| {
        let tracks = [track(None, 0, 10), track(Some(header), start, data.len())];
        boxed(*b"moov", &[facts(), tracks.concat()].concat())
    };
    let start = kind.len() + moov(0).len() + 8;
    [kind, moov(start), boxed(*b"mdat", data)].concat()
}

/// A CR3 whose picture is not there.
pub(crate) fn empty() -> Vec<u8> {
    cr3(&header(), &[])
}

fn header() -> CodedHeader {
    let size = (u32::saturating_from(WIDE + EDGE), u32::saturating_from(LONG));
    CodedHeader { size, tile: size, marks: [14, 0x40, 0], lengths: 0 }
}

#[test]
fn the_file_says_how_the_picture_is_turned() {
    assert!(is_cr3(&empty()));
    assert_eq!(super::super::said::orientation(&empty()), Some(1));
}

#[test]
fn a_file_without_its_picture_is_refused() {
    let whole = cr3(&header(), &doubled(&sensor()));
    assert!(read(&whole).is_none(), "no tiles");
    assert!([20, 200, whole.len() - 1].iter().all(|&end| read(&whole[..end]).is_none()));
}
