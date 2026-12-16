use std::fs;

use image::{Luma, Rgb, RgbImage};
use sin_catalog::quality::BLURRY;

use super::*;
use crate::picture::encode_jpeg;

const PORTRAIT: &[u8] = include_bytes!("../../../sin-faces/tests/fixtures/portrait-a.jpg");
const PAIR: &[u8] = include_bytes!("../../../sin-faces/tests/fixtures/pair.jpg");
const ASTRONAUT: &[u8] = include_bytes!("../../../sin-faces/tests/fixtures/astronaut.jpg");
const SIGN: &[u8] = include_bytes!("../../../sin-text/tests/fixtures/sign.jpg");

fn photo(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).expect("fixture")
}

#[test]
fn sharp_photos_are_sharp_and_blurred_ones_blurry() {
    for bytes in [PORTRAIT, PAIR, ASTRONAUT, SIGN] {
        let grey = photo(bytes).to_luma8();
        let sharp = sharpness(&grey);
        let blurred = sharpness(&imageops::blur(&grey, 2.0));
        assert!(sharp > BLURRY * 3 && blurred <= BLURRY, "{sharp} then {blurred}");
    }
}

#[test]
fn one_busy_part_does_not_make_a_photo_sharp() {
    let mut speck = GrayImage::from_pixel(400, 400, Luma([120]));
    for (x, y, pixel) in speck.enumerate_pixels_mut() {
        if x < 40 && y < 40 && (x + y).is_multiple_of(2) {
            *pixel = Luma([250]);
        }
    }
    assert!(sharpness(&speck) <= BLURRY);
    assert_eq!(sharpness(&GrayImage::new(2, 2)), 0);
}

#[test]
fn big_pictures_are_measured_at_one_size() {
    let checks = |side: u32, square: u32| {
        GrayImage::from_fn(side, side / 2, |x, y| {
            Luma([if (x / square + y / square).is_multiple_of(2) { 40 } else { 200 }])
        })
    };
    assert_eq!(fit(4000, 1000), (1024, 256));
    assert_eq!(fit(10, 4000), (2, 1024));
    let (small, big) = (sharpness(&checks(1000, 8)), sharpness(&checks(2000, 16)));
    assert!(small.abs_diff(big) * 5 <= small, "{small} and {big} are about the same");
}

#[test]
fn qualities_are_kept_in_the_cache() {
    let cache = tempfile::tempdir().expect("temp");
    let (one, two) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
    let mut qualities = Qualities::default();
    assert!(qualities.is_empty() && qualities.needs(one));
    let blink = Quality { sharpness: 50, faces: 2, eyes_closed: 1 };
    qualities.extend([(one, blink), (two, Quality::default())]);
    qualities.save(cache.path()).expect("saved");
    let loaded = Qualities::load(cache.path());
    assert_eq!((loaded.len(), loaded.get(one)), (2, Some(blink)));
    assert!(!loaded.needs(two) && loaded.get(ContentHash::from_bytes([3; 32])).is_none());
    assert!(parse_line("nothex\t1\t2\t3").is_none() && parse_line(&format!("{one}\t1")).is_none());
}

#[test]
fn photos_are_judged_for_blur_and_faces() {
    let root = tempfile::tempdir().expect("root");
    let soft = DynamicImage::ImageRgb8(imageops::blur(&photo(PORTRAIT).to_rgb8(), 3.0));
    fs::write(root.path().join("sharp.jpg"), PORTRAIT).expect("photo");
    fs::write(root.path().join("soft.jpg"), encode_jpeg(&soft, 90)).expect("photo");
    let (sharp, blurred) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
    let photos = vec![
        ("sharp.jpg".into(), sharp),
        ("soft.jpg".into(), blurred),
        ("gone.jpg".into(), ContentHash::from_bytes([3; 32])),
    ];
    let judged = judge(root.path(), &photos, &Cancel::default(), &|_, _| {}).expect("judged");
    let found: HashMap<_, _> = judged.into_iter().collect();
    assert_eq!(found.len(), 2, "the missing photo is left for later");
    let (sharp, blurred) = (found[&sharp], found[&blurred]);
    assert!(!sharp.is_blurry() && blurred.is_blurry(), "{sharp:?} {blurred:?}");
    assert_eq!((sharp.faces, sharp.eyes_closed), (1, 0));
}

#[test]
fn judging_can_be_stopped() {
    let root = tempfile::tempdir().expect("root");
    let cancel = Cancel::default();
    cancel.request();
    let photos = [(PathBuf::from("a.jpg"), ContentHash::from_bytes([1; 32]))];
    assert!(judge(root.path(), &photos, &cancel, &|_, _| {}).is_err());
    let blank = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([90, 90, 90])));
    let detector = Detector::new().expect("model");
    assert_eq!(quality(&detector, &blank), Quality::default());
}
