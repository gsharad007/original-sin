use image::{ImageFormat, Rgb, Rgba};

use super::*;

/// Broad light and shade with fine detail and strong colour on it.
fn scene(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let level = |value: u32| u8::try_from(value.min(255)).unwrap_or(u8::MAX);
        let fine = (x * 31 + y * 17) % 23;
        Rgb([level(x * 200 / width + fine), level(y * 220 / height), level(180 - fine * 4)])
    })
}

fn read(jpeg: &[u8]) -> RgbImage {
    image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).expect("a JPEG").into_rgb8()
}

/// The picture as another encoder writes it, with the standard's codes.
fn plain(picture: &RgbImage, quality: u8) -> Vec<u8> {
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality);
    picture.write_with_encoder(encoder).expect("written");
    jpeg
}

/// How far two pictures are apart: the mean of the squares.
fn apart(one: &RgbImage, other: &RgbImage) -> f64 {
    assert_eq!(one.dimensions(), other.dimensions());
    let pairs = one.as_raw().iter().zip(other.as_raw());
    let sum: u64 = pairs.map(|(a, b)| u64::from(a.abs_diff(*b)).pow(2)).sum();
    f64::from(u32::try_from(sum).expect("small"))
        / f64::from(u32::try_from(one.len()).expect("small"))
}

#[test]
fn pictures_of_every_shape_are_written_and_read_back() {
    for (width, height) in [(1, 1), (7, 3), (8, 8), (9, 17), (640, 130), (3, 400), (333, 65)] {
        let picture = scene(width, height);
        let off = apart(&read(&encoded(&picture.clone().into(), 95)), &picture);
        let plainly = apart(&read(&plain(&picture, 95)), &picture);
        assert!(off < plainly.mul_add(1.05, 0.1), "{width} by {height}: {off}, not {plainly}");
    }
}

#[test]
fn it_is_nearer_the_picture_and_smaller_than_with_the_standard_codes() {
    let picture = scene(700, 500);
    for quality in [30, 75, 92, 100] {
        let ours = encoded(&picture.clone().into(), quality);
        let plain = plain(&picture, quality);
        assert!(ours.len() < plain.len(), "{quality}: {} of {}", ours.len(), plain.len());
        let (off, plainly) = (apart(&read(&ours), &picture), apart(&read(&plain), &picture));
        assert!(off <= plainly * 1.01, "{quality}: {off}, not {plainly}");
    }
}

#[test]
fn flat_colours_come_back_as_they_were() {
    for colour in [[0, 0, 0], [255, 255, 255], [250, 3, 90], [128, 128, 128]] {
        let picture = RgbImage::from_pixel(100, 70, Rgb(colour));
        let jpeg = encoded(&picture.clone().into(), 100);
        let most = read(&jpeg).iter().zip(picture.iter()).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most.is_some_and(|most| most <= 2), "{colour:?}: {most:?}");
    }
    let hidden = RgbaImage::from_pixel(20, 20, Rgba([10, 200, 30, 0]));
    let read = read(&encoded(&hidden.into(), 100));
    assert!(read.get_pixel(9, 9).0[1].abs_diff(200) <= 2, "what it hides is not lost");
}

#[test]
fn the_hardest_edges_and_every_symbol_fit() {
    let mut seed = 1_u32;
    let harsh = RgbImage::from_fn(300, 300, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let on = |bit: u32| if seed >> bit & 1 == 1 { 255 } else { 0 };
        Rgb([on(20), on(22), on(25)])
    });
    let off = apart(&read(&encoded(&harsh.clone().into(), 100)), &harsh);
    assert!(off < 3.0, "{off}");
}

#[test]
fn a_picture_no_jpeg_can_hold_is_none() {
    assert_eq!(encoded(&DynamicImage::new_rgb8(0, 5), 90), Vec::<u8>::new());
    assert_eq!(encoded(&DynamicImage::new_luma8(65_536, 1), 90), Vec::<u8>::new());
    let long = encoded(&DynamicImage::new_luma8(65_535, 9), 90);
    assert_eq!(read(&long).dimensions(), (65_535, 9), "but the longest is");
}

#[test]
fn no_code_is_longer_than_allowed_or_all_ones() {
    let mut counts = [0_u64; 256];
    let (mut one, mut other) = (1, 1);
    for count in counts.iter_mut().take(60) {
        *count = one;
        (one, other) = (other, one + other);
    }
    let code = codes::Code::of(&counts);
    let used: Vec<u32> = code.words().into_iter().filter(|word| *word != 0).collect();
    assert_eq!(used.len(), 60);
    let room: f64 =
        used.iter().map(|word| 0.5_f64.powi(i32::try_from(word & 0xFF).expect("small"))).sum();
    assert!(room < 1.0, "one code is left out: {room}");
    for word in used {
        let (bits, length) = (word >> 8, word & 0xFF);
        assert!(length <= 16 && bits != (1 << length) - 1, "{bits:b} in {length}");
    }
}
