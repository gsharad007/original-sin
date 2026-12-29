use super::super::tests::{Single, directory, doubled};
use super::*;
use crate::fixture::Value;
use crate::{bits::writer::Writer, scene};
use scene::{LONG, WIDE, jpeg_miss};

fn sensor() -> Vec<u16> {
    scene::readings(scene::BAYER, (128.0, 4095.0), 0)
}

/// Codes of four bits each for differences of up to twelve.
fn table() -> Vec<u8> {
    let starts = (0..13_u16).flat_map(|size| (size << 8).to_le_bytes());
    let head = [1, 0].into_iter().chain([0; 12]);
    head.chain(starts).chain([4; 13]).collect()
}

/// The newer kind of maker note: the black levels, and the table after its
/// directory.
fn note() -> Vec<u8> {
    let table = table();
    let entries = |at: u8| {
        directory(&[
            (BLACK, Value::Bytes(vec![128; 4])),
            (TABLE, Value::Other(7, u32::try_from(table.len()).unwrap_or(0), vec![at, 0, 0, 0])),
        ])
    };
    let at = u8::try_from(10 + entries(0).len()).expect("near");
    [&b"PENTAX \0II"[..], &entries(at), &table].concat()
}

fn file(kept: (u16, u16), strips: Vec<Vec<u8>>) -> Single {
    Single { make: "PENTAX", size: (WIDE, LONG), kept, strips, note: note() }
}

/// Readings as the camera compresses them.
fn compressed(samples: &[u16], width: usize) -> Vec<u8> {
    let mut writer = Writer::default();
    for (at, &value) in samples.iter().enumerate() {
        let back = if at % width < 2 { width * 2 } else { 2 };
        let before = at.checked_sub(back).map_or(0, |before| i32::from(samples[before]));
        let difference = i32::from(value) - before;
        let size = 32 - difference.unsigned_abs().leading_zeros();
        writer.put(size, 4);
        writer.put((difference - i32::from(difference < 0)).cast_unsigned(), size);
    }
    writer.bytes()
}

#[test]
fn a_compressed_file_develops_like_its_jpeg() {
    let data = compressed(&sensor(), WIDE);
    assert!(jpeg_miss(&file((12, 65535), vec![data]).bytes()) <= 6);
}

#[test]
fn strips_are_put_together_before_they_are_read() {
    let data = compressed(&sensor(), WIDE);
    let strips = data.chunks(1000).map(<[u8]>::to_vec).collect();
    let camera = file((12, 65535), strips).read().expect("read");
    assert_eq!(camera.readings.samples, sensor());
    assert_eq!((camera.black, camera.bits), (([128.0; 3], true), 12));
}

#[test]
fn readings_are_also_kept_as_they_are_or_packed() {
    let plain = file((16, 1), vec![doubled(&sensor())]).read().expect("read");
    assert_eq!(plain.readings.samples, sensor());
    let mut writer = Writer::default();
    for sample in sensor() {
        writer.put(sample.into(), 12);
    }
    let words = writer.bytes();
    let turned = words.as_chunks::<4>().0.iter().flat_map(|&[a, b, c, d]| [d, c, b, a]);
    let packed = file((12, 1), vec![turned.collect()]).read().expect("read");
    assert_eq!(packed.readings.samples, sensor());
}

#[test]
fn an_older_note_is_a_directory_of_the_file() {
    let mut note = b"AOC\0II".to_vec();
    note.extend(directory(&[(BLACK, Value::Bytes(vec![7; 4]))]));
    let file = Single { note, ..file((16, 1), vec![doubled(&sensor())]) };
    assert_eq!(file.read().map(|camera| camera.black), Some(([7.0; 3], true)));
}

#[test]
fn what_cannot_be_read_is_refused() {
    let data = compressed(&sensor(), WIDE);
    let unknown = Single { note: b"?".to_vec(), ..file((12, 65535), vec![data.clone()]) };
    assert!(unknown.read().is_none(), "no table");
    assert!(file((12, 65535), vec![data[..1000].to_vec()]).read().is_none(), "cut short");
    assert!(file((12, 7), vec![data]).read().is_none(), "kept another way");
    assert!(file((12, 65535), vec![vec![0xff; 20000]]).read().is_none(), "a code not in the table");
}
