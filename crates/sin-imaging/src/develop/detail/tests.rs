use image::Rgba;

use super::*;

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

/// How much the pixels of one column stray from their mean.
fn spread(pixels: &Deep, x: u32) -> f64 {
    let values: Vec<f64> = (0..SIDE).map(|y| f64::from(pixels.get_pixel(x, y).0[0])).collect();
    let mean = values.iter().sum::<f64>() / f64::from(SIDE);
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / f64::from(SIDE)).sqrt()
}

fn mean(pixels: &Deep, columns: std::ops::Range<u32>, channel: usize) -> f64 {
    let count = f64::from((columns.end - columns.start) * SIDE);
    let sum: f64 = columns
        .flat_map(|x| (0..SIDE).map(move |y| (x, y)))
        .map(|(x, y)| f64::from(pixels.get_pixel(x, y).0[channel]))
        .sum();
    sum / count
}

#[test]
fn noise_is_smoothed_and_the_edge_kept() {
    let noisy = halves(2_000);
    let mut smoothed = noisy.clone();
    denoise(&mut smoothed, 100, 1.0);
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
    let mut same = noisy.clone();
    denoise(&mut same, 0, 1.0);
    dehaze(&mut same, 0);
    clarify(&mut same, 0);
    assert_eq!(same, noisy);
    let mut line = Deep::from_pixel(1, 5, Rgba([9, 9, 9, 9]));
    let before = line.clone();
    denoise(&mut line, 50, 1.0);
    dehaze(&mut line, 50);
    clarify(&mut line, 50);
    assert_eq!(line, before, "too small to filter");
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
    let mut smoothed = blotchy.clone();
    denoise(&mut smoothed, 60, 1.0);
    let apart =
        |p: &Deep| p.pixels().map(|p| (f64::from(p.0[0]) - f64::from(p.0[1])).abs()).sum::<f64>();
    assert!(apart(&smoothed) < apart(&blotchy) * 0.5);
}

#[test]
fn a_smaller_copy_is_smoothed_less() {
    let noisy = halves(2_000);
    let (mut full, mut small) = (noisy.clone(), noisy);
    denoise(&mut full, 80, 1.0);
    denoise(&mut small, 80, 0.25);
    assert!(spread(&small, 8) > spread(&full, 8));
}

#[test]
fn clarity_widens_the_step_between_tones_and_its_opposite_narrows_it() {
    let edge = halves(0);
    let step = |p: &Deep| mean(p, 32..33, 1) - mean(p, 31..32, 1);
    let (mut more, mut less) = (edge.clone(), edge.clone());
    clarify(&mut more, 100);
    clarify(&mut less, -100);
    assert!(step(&more) > step(&edge));
    assert!(step(&less) < step(&edge));
    let far = |p: &Deep| mean(p, 0..4, 1);
    assert!((far(&more) - far(&edge)).abs() < 300.0, "flat parts are left alone");
}

/// A scene whose left half is a dark, near object and right half is lit
/// by haze: the sky's light laid over a dim scene.
fn hazy() -> Deep {
    Deep::from_fn(SIDE, SIDE, |x, y| {
        let haze: f32 = if x < SIDE / 2 { 0.1 } else { 0.6 };
        let scene: [f32; 3] =
            if (x / 4 + y / 4) % 2 == 0 { [0.1, 0.3, 0.2] } else { [0.3, 0.2, 0.1] };
        let sky: [f32; 3] = [0.85, 0.9, 0.95];
        let mixed = |c: usize| level(scene[c].mul_add(1.0 - haze, sky[c] * haze));
        Rgba([mixed(0), mixed(1), mixed(2), 65_535])
    })
}

#[test]
fn dehazing_brings_back_the_contrast_of_the_far_part() {
    let before = hazy();
    let mut after = before.clone();
    dehaze(&mut after, 100);
    let contrast = |p: &Deep| {
        let (a, b) = (p.get_pixel(40, 0).0[0], p.get_pixel(44, 0).0[0]);
        f64::from(a.abs_diff(b))
    };
    assert!(contrast(&after) > contrast(&before) * 1.5);
    assert!(mean(&after, 32..64, 2) < mean(&before, 32..64, 2), "and darker, the haze gone");
    let mut veiled = before.clone();
    dehaze(&mut veiled, -100);
    assert!(contrast(&veiled) < contrast(&before));
    assert!(mean(&veiled, 0..32, 0) > mean(&before, 0..32, 0), "haze laid over the near part");
}

#[test]
fn the_sky_is_where_the_darkest_colour_is_lightest() {
    let planes = Planes::of(&hazy());
    let light = sky(&shrunk(&planes));
    assert!(light.iter().all(|&c| c > 0.5), "{light:?}");
    assert!(light[2] > light[0], "bluish, as the haze is");
}

#[test]
fn a_big_picture_is_measured_for_haze_on_a_small_copy() {
    let planes = Planes {
        width: 600,
        height: 300,
        rgb: [vec![0.5; 180_000], vec![0.25; 180_000], vec![1.0; 180_000]],
    };
    let small = shrunk(&planes);
    assert_eq!(small.size(), (200, 100));
    assert!(small.rgb[1].iter().all(|&v| (v - 0.25).abs() < 1e-6));
    let stretched = upscaled(&small.rgb[0], small.size(), (600, 300));
    assert!(stretched.iter().all(|&v| (v - 0.5).abs() < 1e-6));
}

#[test]
fn box_means_reach_the_edges() {
    let plane = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let means = Window::new((3, 2), 1).mean(&plane);
    let expected = [3.0, 3.5, 4.0, 3.0, 3.5, 4.0];
    for (got, want) in means.iter().zip(expected) {
        assert!((got - want).abs() < 1e-5, "{means:?}");
    }
    assert_eq!(least_around(&plane, (3, 2), 1), vec![1.0, 1.0, 2.0, 1.0, 1.0, 2.0]);
    assert_eq!(reach(0.2), 1);
}
