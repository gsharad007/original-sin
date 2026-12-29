use super::super::tests::{file, sensor};
use super::*;
use crate::bits::writer::Writer;
use crate::scene::{LONG, jpeg_miss};

/// Readings as the camera compresses them.
fn compressed(samples: &[u16], width: usize) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.put(0, 56);
    let mut pace = [Pace::default(); 2];
    for (at, &value) in samples.iter().enumerate() {
        let column = at % width;
        if column == 0 {
            pace = [Pace::default(); 2];
        }
        let difference = i32::from(value) - predicted(&samples[..at], column, width);
        put(&mut writer, &mut pace[column % 2], difference);
    }
    writer.bytes()
}

fn put(writer: &mut Writer, pace: &mut Pace, difference: i32) {
    let (step, width) = ((difference >> 2) - pace.lean, pace.width());
    let below = i32::from(step < 0);
    let size = (step ^ -below).cast_unsigned();
    writer.put((below << 2 | difference & 3).cast_unsigned(), 3);
    if size >> width < MOST_NOUGHTS {
        writer.run(size >> width);
    } else {
        writer.put(0, MOST_NOUGHTS);
        writer.put(size >> width << 1, 16 - width);
    }
    writer.put(size, width);
    assert_eq!(pace.after(size, below) << 2 | difference & 3, difference);
}

#[test]
fn a_compressed_file_develops_like_its_jpeg() {
    let sensor = sensor();
    let data = compressed(&sensor, sensor.len() / LONG);
    assert!(data.len() < sensor.len() * 3 / 2, "smaller than packed");
    assert!(jpeg_miss(&file(vec![data]).bytes()) <= 6);
}

#[test]
fn readings_that_jump_about_come_back_as_they_were() {
    let jump = |at: u32| u16::try_from(at.wrapping_mul(2_654_435_761) >> 20).unwrap_or(0);
    let mut samples: Vec<u16> = (0..64 * 20).map(jump).collect();
    samples.extend([0, 4095].repeat(64));
    samples.extend([2000; 64]);
    assert_eq!(read(&compressed(&samples, 64), (64, 23)), Some(samples));
}

#[test]
fn damaged_data_is_refused() {
    assert_eq!(read(&[0xff; 700], (64, 20)), None, "a reading of more than twelve bits");
    assert_eq!(read(&[0; 100], (64, 20)), None, "too short");
    assert_eq!(read(&[0; 100], (usize::MAX, 20)), None);
}
