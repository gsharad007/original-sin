use image::{Luma, Rgb};
use jpeg_decoder::Decoder;

use super::*;
use crate::picture::encode_jpeg;

/// 97 by 61 pixels as cameras keep them, colour at half its width and
/// height.
const HALVED: &[u8] = include_bytes!("../../tests/fixtures/halved.jpg");
/// The same, colour at half its width only, with a restart marker after
/// every five units, of which there are seven in a row.
const RESTARTED: &[u8] = include_bytes!("../../tests/fixtures/restarted.jpg");
/// 80 by 80 pixels, colour at half its width.
const SQUARE: &[u8] = include_bytes!("../../tests/fixtures/square.jpg");
/// As [`HALVED`], coded coarse to fine.
const PROGRESSIVE: &[u8] = include_bytes!("../../tests/fixtures/progressive.jpg");

fn speckled(width: u32, height: u32) -> RgbImage {
    let mut state = 9_u32;
    RgbImage::from_fn(width, height, |x, y| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let [speck, ..] = state.to_be_bytes();
        let slope = u8::try_from((x * 3 + y * 2) % 256).expect("small");
        Rgb([slope, speck, slope / 2 + speck / 2])
    })
}

/// What the usual decoder makes of a file at the same size.
fn usual(bytes: &[u8], side: u16) -> (Vec<u8>, (u32, u32)) {
    let mut decoder = Decoder::new(bytes);
    let (width, height) = decoder.scale(side, side).expect("a jpeg");
    (decoder.decode().expect("decodes"), (width.into(), height.into()))
}

/// Compares a file at every size with the usual decoder, whose colours are
/// worked out more roughly many at a time: one level off at most.
fn compared(name: &str, bytes: &[u8]) {
    for side in [5, 20, 40] {
        let small = decoded(bytes, side.into()).unwrap_or_else(|| panic!("{name} at {side}"));
        let (pixels, size) = usual(bytes, side);
        assert_eq!((small.size, small.pixels.len()), (size, pixels.len()), "{name} at {side}");
        let furthest = small.pixels.iter().zip(&pixels).map(|(one, other)| one.abs_diff(*other));
        assert!(furthest.max() <= Some(1), "{name} at {side}");
    }
}

/// A file with bytes changed where one marker's segment starts.
fn changed(bytes: &[u8], marker: u8, (at, value): (usize, u8)) -> Vec<u8> {
    let place = bytes.windows(2).position(|two| two == [0xFF, marker]).expect("the marker");
    let mut changed = bytes.to_vec();
    changed[place + 4 + at] = value;
    changed
}

#[test]
fn small_pictures_are_as_the_usual_decoder_makes_them() {
    compared("halved", HALVED);
    compared("restarted", RESTARTED);
    compared("square", SQUARE);
    compared("half as high", &changed(SQUARE, 0xC0, (7, 0x12)));
    compared("our own", &encode_jpeg(&speckled(150, 210).into(), 95));
}

#[test]
fn a_small_picture_keeps_its_size_and_its_colours() {
    let small = |is_grey, pixels: &[u8]| Small { size: (2, 1), is_grey, pixels: pixels.to_vec() };
    let colours = small(false, &[1, 2, 3, 4, 5, 6]).picture().expect("whole");
    assert_eq!(colours.as_rgb8().map(|rgb| rgb.get_pixel(1, 0).0), Some([4, 5, 6]));
    let greys = small(true, &[7, 8]).picture().expect("whole");
    assert_eq!(greys.as_luma8().map(|grey| grey.get_pixel(1, 0).0), Some([8]));
    assert!(small(true, &[7]).picture().is_none(), "cut short");
}

#[test]
fn a_share_is_whole_rows_and_whole_pieces() {
    let found = [(5, 7), (6, 4), (7, 7), (14, 7), (1, 9)].map(|(one, other)| rows(one, other));
    assert_eq!(found, [5, 3, 1, 2, 1]);
}

#[test]
fn grey_pictures_are_as_the_usual_decoder_makes_them() {
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90);
    let grey = GrayImage::from_fn(90, 61, |x, y| Luma([u8::try_from(x * y % 256).expect("small")]));
    grey.write_with_encoder(encoder).expect("encodes");
    compared("grey", &bytes);
    assert!(decoded(&bytes, 5).expect("grey").is_grey);
    compared("grey that says it is halved", &changed(&bytes, 0xC0, (7, 0x22)));
}

#[test]
fn colours_are_read_as_they_are_named() {
    let named = |names: [u8; 3]| {
        let mut bytes = HALVED.to_vec();
        for (marker, first, step) in [(0xC0, 6, 3), (0xDA, 1, 2)] {
            for (at, name) in names.into_iter().enumerate() {
                bytes = changed(&bytes, marker, (first + at * step, name));
            }
        }
        bytes
    };
    compared("red, green and blue", &named(*b"RGB"));
    compared("other names in a jfif file", &named([7, 8, 9]));
    assert!(decoded(&named([1, 34, 35]), 5).is_none());
}

#[test]
fn no_room_is_made_for_a_picture_its_file_is_too_short_for() {
    let may_come = |bytes: &[u8]| {
        let header = header::read(bytes).expect("a header");
        Layout::new(&header, 1).expect("small").may_come_from(header.data)
    };
    assert!(may_come(SQUARE) && may_come(HALVED));
    assert!(!may_come(&changed(SQUARE, 0xC0, (1, 0xFF))));
}

#[test]
fn unusual_files_are_left_to_the_usual_decoder() {
    let refused = [
        ("progressive", PROGRESSIVE.to_vec()),
        ("not a jpeg", b"not a jpeg".to_vec()),
        ("cut short", HALVED[..HALVED.len() / 2].to_vec()),
        ("twelve bits", changed(HALVED, 0xC0, (0, 12))),
        ("three blocks across", changed(HALVED, 0xC0, (7, 0x31))),
        ("part of the frequencies", changed(HALVED, 0xDA, (8, 5))),
        ("another table", changed(HALVED, 0xDA, (2, 0x33))),
        ("fewer restarts than it says", changed(RESTARTED, 0xDD, (1, 4))),
        ("no width", changed(&changed(HALVED, 0xC0, (3, 0)), 0xC0, (4, 0))),
    ];
    for (name, bytes) in refused {
        assert!(decoded(&bytes, 5).is_none(), "{name}");
    }
    assert!(decoded(HALVED, 60).is_none(), "wanted whole");
}
