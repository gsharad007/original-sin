//! Raw files made up to read: the scene as a sensor sees it, kept as it is,
//! packed in twelve bits, or as lossless JPEG.

use sin_cast::SaturatingFrom as _;
use sin_raw::fixture::{Dng, Value};

use super::samples::scene;

/// How many strips the readings are kept in when they are compressed.
const STRIPS: u32 = 8;
/// Fujifilm's filter, row by row.
const XTRANS: [u8; 36] = [
    0, 1, 0, 2, 1, 2, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2, 1, 2, 1, 2, 0, 1, 0, 1, 0, 1, 1, 2, 1, 1, 2,
    1, 1, 0, 1,
];
/// How many codes there are of each length, from one bit up, for the
/// seventeen lengths a difference may have.
const COUNTS: [u8; 16] = [0, 0, 6, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0];

const BITS: u16 = 258;
const COMPRESSION: u16 = 259;
const ROWS_PER_STRIP: u16 = 278;
const REPEAT: u16 = 33421;
const COLOURS: u16 = 33422;
const WHITE: u16 = 50717;

/// The kinds of raw file, each with its name.
pub(super) fn files((width, height): (u32, u32)) -> Vec<(&'static str, Vec<u8>)> {
    let bayer = readings((width, height), (&[0, 1, 1, 2], 2));
    let plain = Dng::bayer(width, height, [0, 1, 1, 2], &bayer).with(WHITE, four(4095), false);
    let mut packed = plain.clone().with(BITS, Value::Shorts(vec![12]), false);
    packed.pieces = vec![twelve(&bayer)];
    let rows = height / STRIPS;
    let mut lossless = plain.clone().with(COMPRESSION, Value::Shorts(vec![7]), false).with(
        ROWS_PER_STRIP,
        four(rows),
        false,
    );
    let strip = usize::saturating_from(width) * usize::saturating_from(rows);
    lossless.pieces = bayer.chunks(strip).map(|strip| jpeg((width, rows), strip)).collect();
    let fuji = readings((width, height), (&XTRANS, 6));
    let fuji = Dng::bayer(width, height, [0, 1, 1, 2], &fuji)
        .with(WHITE, four(4095), false)
        .with(REPEAT, Value::Shorts(vec![6, 6]), false)
        .with(COLOURS, Value::Bytes(XTRANS.to_vec()), false);
    vec![
        ("dng", plain.bytes()),
        ("dng of 12 bits", packed.bytes()),
        ("dng, lossless", lossless.bytes()),
        ("dng, x-trans", fuji.bytes()),
    ]
}

fn four(value: u32) -> Value {
    Value::Longs(vec![value])
}

/// The scene through a filter `across` wide: twelve bits a reading.
fn readings(size: (u32, u32), (colours, across): (&[u8], usize)) -> Vec<u16> {
    let (picture, width) = (scene(size, 5), usize::saturating_from(size.0));
    let reading = |(at, pixel): (usize, &image::Rgb<u8>)| {
        let place = at / width % across * across + at % width % across;
        let colour = colours.get(place).map_or(1, |colour| usize::from(*colour));
        u16::from(pixel.0.get(colour).copied().unwrap_or_default()) * 16 + 5
    };
    picture.pixels().enumerate().map(reading).collect()
}

/// Readings of twelve bits, two in three bytes.
fn twelve(readings: &[u16]) -> Vec<u8> {
    let three = |pair: &[u16; 2]| {
        let [_, _, _, _, _, a, b, c] =
            (u64::from(pair[0]) << 12 | u64::from(pair[1])).to_be_bytes();
        [a, b, c]
    };
    readings.as_chunks::<2>().0.iter().flat_map(three).collect()
}

/// Readings as lossless JPEG of two components a pixel, as cameras do so
/// that each is next to one of its colour.
fn jpeg((width, height): (u32, u32), readings: &[u16]) -> Vec<u8> {
    let two = |value: u32| u16::saturating_from(value).to_be_bytes();
    let ([h1, h0], [w1, w0]) = (two(height), two(width / 2));
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xC4, 0, 36, 0];
    out.extend(COUNTS.into_iter().chain(0..=16));
    out.extend([0xFF, 0xC3, 0, 14, 16, h1, h0, w1, w0, 2, 1, 0x11, 0, 2, 0x11, 0]);
    out.extend([0xFF, 0xDA, 0, 10, 2, 1, 0, 2, 0, 1, 0, 0]);
    coded(readings, usize::saturating_from(width), &mut out);
    out.extend([0xFF, 0xD9]);
    out
}

/// Every reading as its difference from the one two before it.
fn coded(readings: &[u16], width: usize, out: &mut Vec<u8>) {
    let (codes, mut held, mut count) = (codes(), 0_u64, 0_u32);
    let mut above = [1 << 15; 2];
    for row in readings.chunks(width) {
        let [mut two_before, mut before] = above;
        for &reading in row {
            let difference = i32::from(reading) - two_before;
            (two_before, before) = (before, i32::from(reading));
            let size = 32 - difference.unsigned_abs().leading_zeros();
            let (code, length) =
                codes.get(usize::saturating_from(size)).copied().unwrap_or_default();
            let below = i32::from(difference < 0);
            let bits = (difference - below).cast_unsigned() & ((1 << size) - 1);
            held = held << (length + size) | u64::from(code) << size | u64::from(bits);
            count += length + size;
            while count >= 8 {
                count -= 8;
                let byte = u8::saturating_from(held >> count & 0xFF);
                out.push(byte);
                out.extend((byte == 0xFF).then_some(0));
            }
        }
        above = row.first_chunk().map_or(above, |first| first.map(i32::from));
    }
    out.push(u8::saturating_from((held << 8 | 0xFF) >> count & 0xFF));
}

/// Each length's code, and how long that is.
fn codes() -> Vec<(u32, u32)> {
    let mut codes = Vec::new();
    let mut code = 0;
    for (length, count) in (1..).zip(COUNTS) {
        codes.extend((0..u32::from(count)).map(|more| (code + more, length)));
        code = (code + u32::from(count)) << 1;
    }
    codes
}
