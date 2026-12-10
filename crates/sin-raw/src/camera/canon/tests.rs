use super::*;
use crate::fixture::{CameraFile, Value};
use crate::ljpeg::tests::{Coding, encode};
use crate::scene::{LONG, WIDE, developed, miss, readings};

/// Covered columns at the left of the made-up sensor.
const EDGE: usize = 16;
const GBRG: [[u8; 2]; 2] = [[1, 2], [0, 1]];

/// The sensor's rows cut into slices of `widths`, each slice's rows in
/// turn, as a CR2 stores them.
fn sliced(samples: &[u16], width: usize, widths: &[usize]) -> Vec<u16> {
    let mut out = Vec::with_capacity(samples.len());
    let mut left = 0;
    for &wide in widths {
        for row in samples.chunks(width) {
            out.extend(&row[left..left + wide]);
        }
        left += wide;
    }
    out
}

/// A CR2 of the made-up scene: a filter of green, blue, red and green,
/// 14 bits from a black of 1024, in three slices, with the lit part of the
/// sensor right of the covered columns.
fn cr2() -> CameraFile {
    let width = WIDE + EDGE;
    let samples = readings(GBRG, (1024.0, 15_000.0), EDGE);
    let stream = sliced(&samples, width, &[48, 48, 48]);
    let coding = Coding { precision: 14, predictor: 1, restart: 0 };
    let short = |v: usize| u16::try_from(v).expect("small");
    let info =
        [34, short(width), short(LONG), 1, 1, short(EDGE), 0, short(width - 1), short(LONG - 1)];
    CameraFile {
        canon: true,
        raw: vec![(SLICES, Value::Shorts(vec![2, 48, 48])), (FILTER, Value::Longs(vec![3]))],
        data: encode(width / 2, 2, &stream, coding),
        note: vec![(SENSOR, Value::Shorts(info.to_vec()))],
        ..CameraFile::default()
    }
}

#[test]
fn a_cr2_is_unsliced_cropped_to_what_saw_light_and_matches_its_jpeg() {
    let bytes = cr2().bytes();
    assert!(is_cr2(&bytes));
    let found = tiff::directories(&bytes).expect("a TIFF");
    let camera = read(&bytes, &found).expect("read");
    assert_eq!((camera.readings.width, camera.readings.height), (WIDE, LONG));
    assert_eq!(camera.readings.pattern, GBRG);
    assert_eq!(camera.readings.samples, readings(GBRG, (1024.0, 15_000.0), 0));
    assert_eq!(camera.black, ([1024.0; 3], true));
    assert_eq!(camera.bits, 14);
    let picture = developed(&bytes).expect("develops");
    assert_eq!((picture.width(), picture.height()), (128, 96));
    assert!(miss(&picture) <= 6, "missed the JPEG by {}", miss(&picture));
}

#[test]
fn without_slices_or_a_maker_note_the_frame_is_the_sensor() {
    let mut file = cr2();
    let samples = readings([[0, 1], [1, 2]], (0.0, 4095.0), 0);
    file.data = encode(WIDE / 2, 2, &samples, Coding { precision: 12, predictor: 1, restart: 0 });
    file.raw = vec![(FILTER, Value::Longs(vec![1]))];
    file.note.clear();
    let bytes = file.bytes();
    let camera = read(&bytes, &tiff::directories(&bytes).expect("a TIFF")).expect("read");
    assert_eq!((camera.readings.width, camera.readings.height, camera.bits), (WIDE, LONG, 12));
    assert_eq!(camera.readings.samples, samples);
    assert_eq!(camera.black, ([0.0; 3], false), "no covered columns, so a guess");
}

#[test]
fn every_filter_code_and_broken_slices() {
    let pattern_of = |code: u32| {
        let file = CameraFile { raw: vec![(FILTER, Value::Longs(vec![code]))], ..cr2() };
        let bytes = file.bytes();
        let found = tiff::directories(&bytes).expect("a TIFF");
        pattern(found.iter().find(|ifd| ifd.has(FILTER)).expect("the raw directory"))
    };
    assert_eq!(pattern_of(1), [[0, 1], [1, 2]]);
    assert_eq!(pattern_of(2), [[1, 0], [2, 1]]);
    assert_eq!(pattern_of(3), GBRG);
    assert_eq!(pattern_of(4), [[2, 1], [1, 0]]);
    let decoded =
        ljpeg::Decoded { width: 5, height: 2, components: 1, precision: 12, samples: vec![0; 10] };
    assert!(unsliced(&decoded, Some(&[1, 2, 1])).is_none(), "slices of three do not fill ten");
    assert_eq!(unsliced(&decoded, None).map(|(width, _)| width), Some(5));
}

#[test]
fn small_raws_and_files_without_sensor_data_are_refused() {
    let mut file = cr2();
    let samples = vec![500_u16; 8 * 4 * 3];
    file.data = encode(8, 3, &samples, Coding { precision: 12, predictor: 1, restart: 0 });
    let bytes = file.bytes();
    assert!(read(&bytes, &tiff::directories(&bytes).expect("a TIFF")).is_none());
    file.data = vec![0xFF, 0xD8, 0xFF, 0xD9];
    let bytes = file.bytes();
    assert!(developed(&bytes).is_none());
}

#[test]
fn no_covered_strip_beside_the_lit_rows_gives_no_black() {
    let readings = Readings::new((16, 2), [[0, 1], [1, 2]], vec![0; 32]).expect("readings");
    assert_eq!(black(&readings, 4, (0, 2)), ([0.0; 3], false), "too narrow a strip");
    assert_eq!(black(&readings, 8, (4, 2)), ([0.0; 3], false), "rows past the sensor");
    assert_eq!(black(&readings, 8, (0, 2)), ([0.0; 3], true));
}
