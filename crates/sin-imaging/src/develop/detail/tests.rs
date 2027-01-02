use image::{DynamicImage, Rgba, imageops};
use sin_catalog::develop::Develop;

use super::noise::Noise;
use super::*;
use crate::develop::chain::{Tool as _, measured};
use crate::develop::tile::Part;
use crate::develop::{Deep, developed_deep};

const SIDE: u32 = 64;

/// A grey picture with a dark left half and a light right half, with
/// pixel noise of `noise` levels of 65,535 laid over it.
fn halves(noise: u16) -> Deep {
    let mut seed = 7_u32;
    Deep::from_fn(SIDE, SIDE, |x, _| {
        let base: u16 = if x < SIDE / 2 { 16_000 } else { 48_000 };
        let mut jitter = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            u16::try_from(seed >> 16).unwrap_or(0) % (2 * noise + 1)
        };
        let mut channel = || (base + jitter()).saturating_sub(noise);
        Rgba([channel(), channel(), channel(), 65_535])
    })
}

fn denoised(pixels: &Deep, noise: u8) -> Deep {
    drawn(pixels, &Develop { noise, ..Develop::default() })
}

fn dehazed(pixels: &Deep, dehaze: i8) -> Deep {
    drawn(pixels, &Develop { dehaze, ..Develop::default() })
}

fn clarified(pixels: &Deep, clarity: i8) -> Deep {
    drawn(pixels, &Develop { clarity, ..Develop::default() })
}

fn drawn(pixels: &Deep, recipe: &Develop) -> Deep {
    developed_deep(&DynamicImage::ImageRgba16(pixels.clone()), recipe, None)
}

/// How much the pixels of one column stray from their mean.
fn spread(pixels: &Deep, x: u32) -> f64 {
    let values: Vec<f64> = (0..SIDE).map(|y| f64::from(pixels.get_pixel(x, y).0[0])).collect();
    let mean = values.iter().sum::<f64>() / f64::from(SIDE);
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / f64::from(SIDE)).sqrt()
}

fn mean(pixels: &Deep, columns: std::ops::Range<u32>, channel: usize) -> f64 {
    let rows = pixels.height();
    let count = f64::from((columns.end - columns.start) * rows);
    let sum: f64 = columns
        .flat_map(|x| (0..rows).map(move |y| (x, y)))
        .map(|(x, y)| f64::from(pixels.get_pixel(x, y).0[channel]))
        .sum();
    sum / count
}

#[test]
fn noise_is_smoothed_and_the_edge_kept() {
    let noisy = halves(2_000);
    let smoothed = denoised(&noisy, 100);
    for x in [8, 56] {
        assert!(spread(&smoothed, x) < spread(&noisy, x) * 0.6, "column {x}");
    }
    let step = |p: &Deep| mean(p, 34..36, 1) - mean(p, 28..30, 1);
    assert!(step(&smoothed) > step(&noisy) * 0.9, "the edge stays sharp");
    let mut alpha = smoothed.pixels().map(|p| p.0[3]);
    assert!(alpha.all(|a| a == 65_535));
}

#[test]
fn nothing_asked_changes_nothing() {
    let noisy = halves(2_000);
    assert_eq!(drawn(&noisy, &Develop::default()), noisy);
    let line = Deep::from_pixel(1, 5, Rgba([9, 9, 9, 9]));
    for line in [line, Deep::from_pixel(1, 1, Rgba([9, 9, 9, 9]))] {
        for made in [denoised(&line, 50), dehazed(&line, 50), clarified(&line, 50)] {
            assert_eq!(made, line, "nothing to find on a thin line of one colour");
        }
    }
}

#[test]
fn colour_noise_is_smoothed_more_than_brightness() {
    let mut seed = 3_u32;
    let blotchy = Deep::from_fn(SIDE, SIDE, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let tilt = i32::try_from(seed >> 20).unwrap_or(0) - 2_048;
        let level = |shift: i32| u16::try_from(30_000 + shift).unwrap_or(0);
        Rgba([level(tilt), level(-tilt / 2), level(tilt), 65_535])
    });
    let smoothed = denoised(&blotchy, 60);
    let apart =
        |p: &Deep| p.pixels().map(|p| (f64::from(p.0[0]) - f64::from(p.0[1])).abs()).sum::<f64>();
    assert!(apart(&smoothed) < apart(&blotchy) * 0.5);
}

#[test]
fn noise_reaches_less_far_the_smaller_the_picture() {
    let margin = |scale| Noise::new(70, scale).expect("a tool").margin();
    assert_eq!([1.0, 0.6, 0.5, 0.1].map(margin), [16, 12, 8, 4]);
}

#[test]
fn a_smaller_copy_is_smoothed_less() {
    let noisy = halves(2_000);
    let photo = DynamicImage::ImageRgba16(noisy);
    let left = |scale: f64| {
        let mut tile = measured(&photo, &Develop::default());
        Noise::new(80, scale).expect("a tool").work(&mut tile);
        let column: Vec<f32> = tile.rgb[0].iter().skip(8).step_by(64).copied().collect();
        let mean = column.iter().sum::<f32>() / 64.0;
        column.iter().map(|level| (level - mean).powi(2)).sum::<f32>()
    };
    assert!(left(0.25) > left(1.0));
}

#[test]
fn clarity_widens_the_step_between_tones_and_its_opposite_narrows_it() {
    let edge = halves(0);
    let step = |p: &Deep| mean(p, 32..33, 1) - mean(p, 31..32, 1);
    let (more, less) = (clarified(&edge, 100), clarified(&edge, -100));
    assert!(step(&more) > step(&edge));
    assert!(step(&less) < step(&edge));
    let far = |p: &Deep| mean(p, 0..4, 1);
    assert!((far(&more) - far(&edge)).abs() < 300.0, "flat parts are left alone");
}

/// The side of the hazy scene: wide enough for its patches to span its
/// squares.
const WIDE: u32 = 256;

/// A scene whose left half is a dark, near object and right half is lit
/// by haze: the sky's light laid over a dim scene.
fn hazy() -> Deep {
    Deep::from_fn(WIDE, WIDE, |x, y| {
        let haze: f32 = if x < WIDE / 2 { 0.1 } else { 0.6 };
        let scene: [f32; 3] =
            if (x / 4 + y / 4) % 2 == 0 { [0.1, 0.3, 0.2] } else { [0.3, 0.2, 0.1] };
        let sky: [f32; 3] = [0.85, 0.9, 0.95];
        let level = |light: f32| u16::saturating_from(light * 65_535.0);
        let mixed = |c: usize| level(scene[c].mul_add(1.0 - haze, sky[c] * haze));
        Rgba([mixed(0), mixed(1), mixed(2), 65_535])
    })
}

#[test]
fn dehazing_brings_back_the_contrast_of_the_far_part() {
    let before = hazy();
    let after = dehazed(&before, 100);
    let contrast = |p: &Deep| {
        let (a, b) = (p.get_pixel(160, 0).0[0], p.get_pixel(164, 0).0[0]);
        f64::from(a.abs_diff(b))
    };
    assert!(contrast(&after) > contrast(&before) * 1.5);
    assert!(mean(&after, 128..256, 2) < mean(&before, 128..256, 2), "and darker, the haze gone");
    let veiled = dehazed(&before, -100);
    assert!(contrast(&veiled) < contrast(&before));
    assert!(mean(&veiled, 0..128, 0) > mean(&before, 0..128, 0), "haze laid over the near part");
}

/// A near, dark object from the left up to the middle, before a far scene
/// a good deal lighter for its haze.
fn object_before_haze() -> Deep {
    Deep::from_fn(WIDE, WIDE, |x, y| {
        let fine = if (x + y) % 2 == 0 { 0.0 } else { 0.06 };
        let level = |light: f32| u16::saturating_from((light + fine) * 65_535.0);
        let [red, green, blue] = if y < 32 {
            [0.8, 0.85, 0.9]
        } else if x < WIDE / 2 {
            [0.05, 0.1, 0.06]
        } else {
            [0.5, 0.6, 0.55]
        };
        Rgba([level(red), level(green), level(blue), 65_535])
    })
}

#[test]
fn haze_is_taken_away_right_up_to_what_stands_before_it() {
    let before = object_before_haze();
    let after = dehazed(&before, 100);
    let light = |columns: std::ops::Range<u32>| {
        let below = imageops::crop_imm(&after, 0, 64, WIDE, WIDE - 64).to_image();
        mean(&below, columns, 1) / 257.0
    };
    let open = light(200..240);
    assert!((light(134..144) - open).abs() < 0.1, "no veil beside it");
    // WHY: less than this and grain would be cleared pixel by pixel, more and the edge would blur
    assert!((2.5..4.5).contains(&(light(128..129) - open)), "{} at the edge", light(128..129));
}

#[test]
fn the_sky_is_where_the_darkest_colour_is_lightest() {
    let before = hazy();
    let veiled = dehazed(&before, -100);
    // WHY: the thickest haze laid on goes half the way to the sky's light
    let sky = [0, 1, 2].map(|channel| {
        mean(&veiled, 0..WIDE, channel).mul_add(2.0, -mean(&before, 0..WIDE, channel))
    });
    assert!(sky.iter().all(|&light| light > 0.5 * 65_535.0), "{sky:?}");
    assert!(sky[2] > sky[0], "bluish, as the haze is");
}

#[test]
fn box_means_reach_the_edges() {
    let plane = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let means = Window { width: 3, radius: 1 }.mean(&plane);
    let expected = [3.0, 3.5, 4.0, 3.0, 3.5, 4.0];
    for (got, want) in means.iter().zip(expected) {
        assert!((got - want).abs() < 1e-5, "{means:?}");
    }
    assert_eq!(Window { width: 3, radius: 9 }.mean(&plane), [3.5; 6]);
}

#[test]
fn the_least_of_a_window_is_found_whatever_its_width() {
    let plane = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    assert_eq!(least_around(&plane, 3, 1), [1.0, 1.0, 2.0, 1.0, 1.0, 2.0]);
    let line: Vec<f32> = [9, 4, 7, 7, 8, 2, 9, 9, 9, 6, 5].map(f32::nearest_from).to_vec();
    for radius in 0..=12 {
        let least = |at: usize| {
            let near = &line[at.saturating_sub(radius)..(at + radius + 1).min(line.len())];
            near.iter().copied().fold(f32::MAX, f32::min)
        };
        let expected: Vec<f32> = (0..line.len()).map(least).collect();
        assert_eq!(least_along(&line, 1, radius), expected, "{radius} either side");
        assert_eq!(least_around(&line, 1, radius), expected, "down as along");
        let most = most_around(&line.iter().map(|value| -value).collect::<Vec<f32>>(), 1, radius);
        assert_eq!(most, expected.iter().map(|value| -value).collect::<Vec<f32>>());
    }
}

#[test]
fn a_field_is_read_the_same_whichever_part_is_read() {
    let values: Vec<f32> = (0..48).map(|at| f32::nearest_from(at * 7 % 31)).collect();
    let field = Field::new([values], 8);
    let whole = (640, 480);
    let read = |part| {
        let mut tile = Tile::filled((part, whole), false, |_, _| {});
        field.over(&mut tile, |_, _, [value]| [value; 3]);
        tile
    };
    let (all, part) = (read(Part::all(whole)), read(Part { corner: (100, 211), size: (50, 3) }));
    for (row, y) in part.rgb[0].chunks(50).zip(211..) {
        assert_eq!(row, &all.rgb[0][y * 640 + 100..][..50]);
    }
    assert_eq!((all.rgb[0][0], all.rgb[0][639]), (0.0, 18.0), "the edge carries on");
}
