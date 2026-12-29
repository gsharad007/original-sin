use super::super::strip::tests::coded;
use super::super::tests::{raf, sensor};
use super::*;
use crate::scene::{BAYER, LONG, WIDE, jpeg_miss};
use sin_cast::SaturatingFrom;

/// How wide the strips are here; three of them reach past the sensor.
const ACROSS: usize = 48;

/// The header for the scene's sensor.
fn header(kind: u8) -> Vec<u8> {
    let mut out = vec![b'I', b'S', LOSSLESS, kind, 14];
    let sides = [LONG, WIDE.next_multiple_of(ACROSS), WIDE, ACROSS];
    out.extend(sides.iter().flat_map(|&side| u16::saturating_from(side).to_be_bytes()));
    out.push(3);
    out.extend([0, 16]);
    out
}

fn compressed(samples: &[u16], pattern: &Pattern) -> Vec<u8> {
    let strip = |index: usize| {
        let rows = samples.chunks(WIDE).flat_map(|row| {
            let part = row.iter().copied().skip(index * ACROSS);
            part.chain(std::iter::repeat(0)).take(ACROSS)
        });
        coded(&rows.collect::<Vec<_>>(), ACROSS, pattern)
    };
    let strips = [0, 1, 2].map(strip);
    let kind = if pattern.block() == 3 { XTRANS } else { 0 };
    let lengths = strips.iter().flat_map(|strip| u32::saturating_from(strip.len()).to_be_bytes());
    let mut out: Vec<u8> = header(kind).into_iter().chain(lengths).collect();
    out.resize(out.len().next_multiple_of(ALIGNED), 0);
    out.extend(strips.concat());
    out
}

#[test]
fn compressed_files_develop_like_their_jpegs() {
    for pattern in [FILTER, BAYER] {
        let data = compressed(&sensor(pattern), &pattern);
        assert!(is_compressed(&data));
        let miss = jpeg_miss(&raf(pattern, data).bytes());
        assert!(miss <= 8, "missed the JPEG by {miss}");
    }
}

#[test]
fn a_header_that_does_not_fit_the_sensor_is_refused() {
    let data = compressed(&sensor(FILTER), &FILTER);
    let shape = (WIDE, LONG);
    let read_with = |at: usize, byte: u8| {
        let mut data = data.clone();
        data[at] = byte;
        read(&data, shape, &FILTER)
    };
    assert!(read_with(0, b'I').is_some());
    let wrong = [(2, 0), (3, 0), (4, 40), (6, 95), (10, 127), (12, 47), (12, 6), (13, 2)];
    assert!(wrong.iter().all(|&(at, byte)| read_with(at, byte).is_none()));
    assert!(read_with(HEADER, 0xff).is_none(), "a strip longer than the file");
    assert!(read(&data, shape, &BAYER).is_none(), "another filter");
    assert!(read(&data[..14], shape, &FILTER).is_none());
}
