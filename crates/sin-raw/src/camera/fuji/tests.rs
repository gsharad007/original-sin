use super::super::tests::doubled;
use super::compressed::FILTER as XTRANS;
use super::*;
use crate::fixture::{Tiff, Value};
use crate::scene::{BAYER, LONG, WIDE, jpeg_miss, readings};
use sin_cast::SaturatingFrom;

/// A RAF being made: the sensor's filter, its readings' bits and bytes,
/// the black level at each place of the filter, and the camera's JPEG.
pub(super) struct Raf {
    pub pattern: Pattern,
    pub bits: u16,
    pub data: Vec<u8>,
    pub black: Vec<u16>,
    pub jpeg: Vec<u8>,
}

impl Raf {
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut out = b"FUJIFILMCCD-RAW 0201".to_vec();
        out.resize(0x94, 0);
        for (at, part) in
            [(JPEG, self.jpeg.clone()), (FACTS, self.facts()), (SENSOR, self.sensor())]
        {
            let place = [out.len(), part.len()].map(u32::saturating_from);
            let place: Vec<u8> = place.into_iter().flat_map(u32::to_be_bytes).collect();
            out.splice(at..at + 8, place);
            out.extend(part);
        }
        out
    }

    fn facts(&self) -> Vec<u8> {
        let two = |down: usize, across: usize| {
            [down, across].iter().flat_map(|&v| u16::saturating_from(v).to_be_bytes()).collect()
        };
        let mut facts: Vec<(u16, Vec<u8>)> =
            vec![(0x100, vec![1; 3]), (CORNER, two(0, 0)), (SIZE, two(LONG, WIDE))];
        if let Pattern::XTrans(colours) = &self.pattern {
            facts.push((FILTER, colours.as_flattened().iter().rev().copied().collect()));
        }
        let head = u32::saturating_from(facts.len()).to_be_bytes().to_vec();
        facts.iter().fold(head, |mut out, (tag, bytes)| {
            out.extend(tag.to_be_bytes());
            out.extend(u16::saturating_from(bytes.len()).to_be_bytes());
            out.extend(bytes);
            out
        })
    }

    fn sensor(&self) -> Vec<u8> {
        let mut file = Tiff::new(false);
        let start = file.blob(&self.data);
        let long = |v: usize| Value::Longs(vec![u32::saturating_from(v)]);
        let raw = [
            (WIDTH, long(WIDE)),
            (HEIGHT, long(LONG)),
            (BITS, Value::Shorts(vec![self.bits])),
            (START, Value::Longs(vec![start])),
            (LENGTH, long(self.data.len())),
            (BLACK, Value::Shorts(self.black.clone())),
        ];
        let raw = file.directory(&raw, 0);
        let main = file.directory(&[(READINGS, Value::Longs(vec![raw]))], 0);
        file.finished(main)
    }
}

/// The scene through a filter, at fourteen bits.
pub(super) fn sensor(pattern: Pattern) -> Vec<u16> {
    readings(pattern, (1024.0, 16_383.0), 0)
}

/// A file whose sensor's readings are kept so.
pub(super) fn raf(pattern: Pattern, data: Vec<u8>) -> Raf {
    let black = vec![1024; if pattern == BAYER { 4 } else { 36 }];
    Raf { pattern, bits: 14, data, black, jpeg: Vec::new() }
}

#[test]
fn x_trans_readings_develop_like_the_jpeg() {
    let miss = jpeg_miss(&raf(XTRANS, doubled(&sensor(XTRANS))).bytes());
    assert!(miss <= 8, "missed the JPEG by {miss}");
}

#[test]
fn packed_readings_have_their_lowest_bits_first() {
    let sensor = sensor(XTRANS);
    let mut data = vec![0; sensor.len() * 14 / 8];
    for (index, &sample) in sensor.iter().enumerate() {
        let (at, by) = (index * 14 / 8, index * 14 % 8);
        let bits = (u32::from(sample) << by).to_le_bytes();
        data.iter_mut().skip(at).zip(bits).for_each(|(slot, byte)| *slot |= byte);
    }
    let camera = read(&raf(XTRANS, data).bytes()).expect("read");
    assert_eq!(camera.readings.samples, sensor);
    assert_eq!((camera.black, camera.bits), (([1024.0; 3], true), 14));
}

#[test]
fn a_file_that_lists_no_filter_has_the_common_one() {
    let camera = read(&raf(BAYER, doubled(&sensor(BAYER))).bytes()).expect("read");
    assert_eq!(camera.readings.pattern, BAYER);
}

#[test]
fn each_colours_black_is_the_mean_of_its_places() {
    assert_eq!(by_place(&[1, 2, 4, 9], &BAYER), Some([1.0, 3.0, 9.0]));
    let levels: Vec<u64> = (0..36).map(|at| [10, 20, 30][XTRANS.colour(at % 6, at / 6)]).collect();
    assert_eq!(by_place(&levels, &XTRANS), Some([10.0, 20.0, 30.0]));
    assert_eq!(by_place(&[1, 2, 3], &BAYER), None);
}

#[test]
fn the_jpegs_exif_says_how_the_picture_is_turned() {
    let mut exif = Tiff::new(true);
    let main = exif.directory(&[(274, Value::Shorts(vec![8]))], 0);
    let exif = exif.finished(main);
    let length = u16::saturating_from(exif.len() + 8).to_be_bytes();
    let jpeg = [b"\xff\xd8\xff\xe1", &length[..], b"Exif\0\0", &exif].concat();
    let bytes = Raf { jpeg, ..raf(BAYER, doubled(&sensor(BAYER))) }.bytes();
    assert_eq!(super::super::said::orientation(&bytes), Some(8));
    assert_eq!(crate::details(&bytes), Some(exif));
    let shown = (u32::saturating_from(WIDE), u32::saturating_from(LONG));
    assert_eq!(crate::size(&bytes), Some(shown));
    let without = raf(BAYER, Vec::new()).bytes();
    assert_eq!(super::super::said::orientation(&without), None);
}

#[test]
fn a_file_cut_short_is_refused() {
    let whole = raf(XTRANS, doubled(&sensor(XTRANS))).bytes();
    assert!(is_raf(&whole) && read(&whole).is_some());
    assert!(
        [10, 0x70, 0x94, 300, whole.len() - 1].iter().all(|&end| read(&whole[..end]).is_none())
    );
    assert!(read(&raf(XTRANS, vec![0; 1000]).bytes()).is_none(), "fewer readings than it says");
}
