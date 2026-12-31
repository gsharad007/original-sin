use super::super::tests::{Single, directory, doubled};
use super::*;
use crate::bits::writer::Writer;
use crate::fixture::Value;
use crate::scene::{BAYER, LONG, WIDE, jpeg_miss, readings};
use sin_cast::SaturatingFrom;

const BLACK_LEVEL: u8 = 64;
/// Covered columns on the left.
const EDGE: usize = 8;

/// The scene on a sensor with covered columns.
pub(super) fn sensor() -> Vec<u16> {
    readings(BAYER, (BLACK_LEVEL.into(), 4095.0), EDGE)
}

/// A maker note that starts with `mark`, pointing on to the black levels
/// and to where the picture lies on the sensor.
fn note(mark: &[u8], pointer: impl Fn(u32) -> Value) -> Vec<u8> {
    let short = |value: usize| Value::Shorts(vec![u16::saturating_from(value)]);
    let inner = directory(&[
        (BLACK, Value::Bytes(vec![BLACK_LEVEL; 4])),
        (LEFT, short(EDGE)),
        (TOP, short(0)),
        (WIDTH, short(WIDE)),
        (HEIGHT, short(LONG)),
    ]);
    let at = mark.len() + directory(&[(PROCESSING, short(0))]).len();
    let outer = directory(&[(PROCESSING, pointer(u32::saturating_from(at)))]);
    [mark, &outer, &inner].concat()
}

/// A file with the sensor's readings kept in these strips.
pub(super) fn file(strips: Vec<Vec<u8>>) -> Single {
    let note = note(b"OLYMPUS\0II\x03\0", |at| Value::Longs(vec![at]));
    Single { make: "OLYMPUS CORPORATION", size: (WIDE + EDGE, LONG), kept: (16, 1), strips, note }
}

/// Readings of twelve bits end to end, the highest bits first.
fn packed(samples: &[u16]) -> Vec<u8> {
    let mut writer = Writer::default();
    for &sample in samples {
        writer.put(sample.into(), 12);
    }
    writer.bytes()
}

#[test]
fn readings_two_bytes_each_develop_like_the_jpeg() {
    assert!(jpeg_miss(&file(vec![doubled(&sensor())]).bytes()) <= 6);
}

#[test]
fn packed_readings_come_in_words_of_four_bytes() {
    let words = packed(&sensor());
    let turned = words.as_chunks::<4>().0.iter().flat_map(|&[a, b, c, d]| [d, c, b, a]);
    assert!(jpeg_miss(&file(vec![turned.collect()]).bytes()) <= 6);
}

#[test]
fn compact_cameras_keep_every_other_row_first() {
    let (sensor, width) = (sensor(), WIDE + EDGE);
    let every_other = |first: usize| -> Vec<u16> {
        sensor.chunks(width).skip(first).step_by(2).flatten().copied().collect()
    };
    let mut data = packed(&every_other(0));
    data.resize(data.len().next_multiple_of(BLOCK), 0);
    data.extend(packed(&every_other(1)));
    assert!(jpeg_miss(&file(vec![data, vec![0; 4]]).bytes()) <= 6);
}

#[test]
fn the_maker_note_says_what_is_shown_and_how_black_reads() {
    let camera = file(vec![doubled(&sensor())]).read().expect("read");
    assert_eq!((camera.readings.width, camera.readings.height), (WIDE, LONG));
    assert_eq!((camera.black, camera.bits), (([64.0; 3], true), 12));
}

#[test]
fn om_system_marks_its_note_another_way() {
    let pointer = |at: u32| Value::Other(7, 66, at.to_le_bytes().to_vec());
    let newer = note(b"OM SYSTEM\0\0\0II\x04\0", pointer);
    let file = file(vec![doubled(&sensor())]);
    let camera = Single { make: "OM Digital Solutions", note: newer, ..file }.read();
    assert_eq!(camera.map(|camera| camera.black), Some(([64.0; 3], true)));
}

#[test]
fn without_a_note_it_knows_everything_is_shown_and_black_is_not_known() {
    let file = file(vec![doubled(&sensor())]);
    let camera = Single { note: b"SOMETHING ELSE".to_vec(), ..file }.read().expect("read");
    assert_eq!(camera.readings.width, WIDE + EDGE);
    assert_eq!(camera.black, ([0.0; 3], false));
}

#[test]
fn a_file_cut_short_is_refused() {
    assert!(file(vec![vec![1; 100]]).read().is_none());
    assert!(file(vec![vec![1; 100], vec![1; 4]]).read().is_none());
}

#[test]
fn a_file_of_a_size_no_sensor_has_is_refused() {
    let sized = |size| Single { size, ..file(vec![vec![1; 4096], vec![1; 4]]) }.read();
    assert!([(0, LONG), (WIDE, 0), (1 << 31, 1 << 31)].map(sized).iter().all(Option::is_none));
}
