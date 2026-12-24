use std::fs;
use std::path::PathBuf;

use image::{DynamicImage, ImageFormat, Rgb};

use sin_catalog::Rotation;

use super::*;
use sin_cast::SaturatingFrom;
use sin_output::made::Origin;

const WIDTH: u32 = 512;
const HEIGHT: u32 = 384;
/// The side of each block of even light in the scene.
const BLOCK: u32 = 8;
/// The exposures of the bracket, darkest first, and how each is shifted.
const BRACKET: [(f64, (i32, i32)); 3] = [(0.125, (3, -2)), (1.0, (0, 0)), (8.0, (-5, 4))];

/// The light of the scene in each block, from 0.002 to 6, each block's
/// colour a little warm or cool.
fn light(x: i64, y: i64) -> [f64; 3] {
    let (bx, by) = (x.div_euclid(i64::from(BLOCK)), y.div_euclid(i64::from(BLOCK)));
    let hash = ((bx * 73_856_093) ^ (by * 19_349_663)).rem_euclid(1_000_003);
    let level =
        0.002 * 3000_f64.powf(f64::from(u32::try_from(hash % 1000).expect("small")) / 999.0);
    let tint = if hash % 2 == 0 { [1.0, 0.9, 0.8] } else { [0.85, 0.9, 1.0] };
    tint.map(|share| level * share)
}

/// The scene as a camera at `exposure` sees it, shifted by `(dx, dy)`: at
/// `(x + dx, y + dy)` it shows what the unshifted photo shows at `(x, y)`.
fn taken(exposure: f64, shift: (i32, i32)) -> Deep {
    taken_of(light, exposure, shift)
}

fn taken_of(scene: fn(i64, i64) -> [f64; 3], exposure: f64, (dx, dy): (i32, i32)) -> Deep {
    Deep::from_fn(WIDTH, HEIGHT, |x, y| {
        let light = scene(i64::from(x) - i64::from(dx), i64::from(y) - i64::from(dy));
        Rgb(light.map(|value| sample((value * exposure).clamp(0.0, 1.0).powf(1.0 / 2.2))))
    })
}

/// A 16-bit sample of a value from 0 to 1.
fn sample(value: f64) -> u16 {
    u16::saturating_from((value * 65535.0).round())
}

fn greys(pictures: &[Deep]) -> Vec<GrayImage> {
    pictures.iter().map(|picture| seen(picture).grey).collect()
}

#[test]
fn shifted_exposures_are_lined_up_with_the_middle_one() {
    let pictures: Vec<Deep> =
        BRACKET.iter().map(|&(exposure, shift)| taken(exposure, shift)).collect();
    let looks: Vec<Look> = pictures.iter().map(seen).collect();
    assert_eq!(middle(&looks), 1, "the middle exposure is the reference");
    let greys = greys(&pictures);
    let shifts = align::shifts(&greys.iter().collect::<Vec<_>>(), 1);
    assert_eq!(shifts, BRACKET.map(|(_, shift)| shift));
    let window = window((WIDTH, HEIGHT), &shifts).expect("window");
    assert_eq!(window, Window { x: 5, y: 2, width: 504, height: 378 });
}

#[test]
fn photos_alike_fuse_into_themselves() {
    let photo = taken(1.0, (0, 0));
    let mut blend = fuse::Blend::new(WIDTH, HEIGHT);
    for _ in 0..3 {
        blend.add(&photo, (0, 0));
    }
    let fused = blend.finish();
    let worst = photo.as_raw().iter().zip(fused.as_raw()).map(|(a, b)| a.abs_diff(*b)).max();
    assert!(worst <= Some(2), "{worst:?}");
}

/// A bright, textured sky over deep, textured shade, both far larger than
/// the blocks: from 3 to 6 above, from 0.002 to 0.01 below.
fn sky_and_shade(x: i64, y: i64) -> [f64; 3] {
    let texture = light(x, y)[1].log(3000.0) + 0.83;
    let level = if y < i64::from(HEIGHT / 2) {
        3.0_f64.mul_add(texture, 3.0)
    } else {
        0.008_f64.mul_add(texture, 0.002)
    };
    [level; 3]
}

/// The mean and the spread of the green samples in a patch far from the
/// line between sky and shade.
fn patch(picture: &Deep, top: u32) -> (f64, f64) {
    let samples: Vec<f64> = (top..top + 64)
        .flat_map(|y| (192..320).map(move |x| (x, y)))
        .map(|(x, y)| f64::from(picture.get_pixel(x, y).0[1]))
        .collect();
    let count = f64::from(u32::try_from(samples.len()).expect("small"));
    let mean = samples.iter().sum::<f64>() / count;
    let spread = samples.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / count;
    (mean, spread.sqrt())
}

#[test]
fn fusing_keeps_the_shadows_of_the_bright_photo_and_the_highlights_of_the_dark() {
    let pictures: Vec<Deep> =
        BRACKET.iter().map(|&(exposure, _)| taken_of(sky_and_shade, exposure, (0, 0))).collect();
    let mut blend = fuse::Blend::new(WIDTH, HEIGHT);
    for picture in &pictures {
        blend.add(picture, (0, 0));
    }
    let fused = blend.finish();
    let middle = &pictures[1];
    assert_eq!(patch(middle, 64), (65535.0, 0.0), "the middle exposure loses the sky");
    let (sky, texture) = patch(&fused, 64);
    assert!(sky < 64_000.0 && texture > 500.0, "the sky keeps its texture: {sky} \u{b1} {texture}");
    let ((dark, _), (lifted, _)) = (patch(middle, 256), patch(&fused, 256));
    assert!(lifted > dark + 2000.0, "shadows come up: {dark} to {lifted}");
}

/// Writes the bracket into a library as 16-bit PNGs.
fn library() -> (tempfile::TempDir, Vec<Source>) {
    let root = tempfile::tempdir().expect("tempdir");
    let items = BRACKET
        .iter()
        .enumerate()
        .map(|(at, &(exposure, shift))| {
            let relative = PathBuf::from(format!("bracket-{at}.png"));
            let picture = DynamicImage::ImageRgb16(taken(exposure, shift));
            picture.save_with_format(root.path().join(&relative), ImageFormat::Png).expect("png");
            Source {
                content: sin_engine::hash_of(&[u8::try_from(at).unwrap_or_default()]),
                rotation: Rotation::default(),
                origin: Origin { relative, ..Origin::default() },
            }
        })
        .collect();
    (root, items)
}

#[test]
fn a_bracket_in_the_library_merges_cut_to_what_all_cover() {
    let (root, items) = library();
    let steps = std::sync::Mutex::new(Vec::new());
    let report = |done| steps.lock().expect("lock").push(done);
    let merged = merge(root.path(), &items, &Cancel::default(), &report).expect("merged");
    assert_eq!((merged.reference, merged.picture.dimensions()), (1, (504, 378)));
    let making = merged.making(&items);
    let wanted = ("HDR".to_owned(), vec![("Reference".to_owned(), "2".to_owned())]);
    assert_eq!((making.what, making.settings), wanted);
    assert_eq!(making.originals[2], items[2].original());
    let mut steps = steps.into_inner().expect("steps");
    steps.sort_unstable();
    assert_eq!(steps, [1, 2, 3, 4, 5, 6]);
}

#[test]
fn what_cannot_be_merged_says_why() {
    let (root, items) = library();
    let cancel = Cancel::default();
    let run = |items: &[Source]| merge(root.path(), items, &cancel, &|_| {}).expect_err("refused");
    assert_eq!(run(&items[..1]), "Choose two or more photos to merge.");
    let small = DynamicImage::ImageRgb16(Deep::new(20, 10));
    small.save_with_format(root.path().join("small.png"), ImageFormat::Png).expect("png");
    let mut odd = items.clone();
    odd[2].origin.relative = "small.png".into();
    assert_eq!(run(&odd), "The photos are not all the same size, so they cannot be merged.");
    fs::write(root.path().join("broken.png"), b"not a picture").expect("write");
    odd[2].origin.relative = "broken.png".into();
    assert_eq!(run(&odd), "broken.png could not be read.");
    cancel.request();
    assert_eq!(run(&items), "Stopped merging the photos.");
}

#[test]
fn turned_photos_are_merged_as_they_are_shown() {
    let (root, mut items) = library();
    for item in &mut items {
        item.rotation = Rotation::quarter_turns(1);
    }
    let merged = merge(root.path(), &items, &Cancel::default(), &|_| {}).expect("merged");
    assert_eq!(merged.picture.dimensions(), (378, 504));
}
