use image::{Rgba, RgbaImage};
use sin_catalog::develop::{Adjust, Crop, Curve, Effect, Finish, Neutral, Optic, Part};

use super::sharpen::soft;
use super::*;

fn gradient(width: u32, height: u32) -> DynamicImage {
    let pixels = RgbaImage::from_fn(width, height, |x, y| {
        let level = u8::try_from((x * 200 / width.max(1)) + 20).unwrap_or(u8::MAX);
        Rgba([level, level, u8::try_from(y % 256).unwrap_or(0), 255])
    });
    DynamicImage::ImageRgba8(pixels)
}

fn recipe(adjusts: &[Adjust]) -> Develop {
    let mut develop = Develop::default();
    for adjust in adjusts {
        adjust.apply(&mut develop);
    }
    develop
}

/// Any graphics card, software included. Where none is found the test
/// passes without drawing, unless `SIN_REQUIRE_GPU` asks for one.
fn card() -> Option<Gpu> {
    let found = Gpu::find(true);
    let required = std::env::var_os("SIN_REQUIRE_GPU").is_some();
    assert!(found.is_some() || !required, "no graphics card was found");
    found
}

/// A gradient with a fine pattern on it, so sharpening has edges.
fn detailed(width: u32, height: u32) -> DynamicImage {
    let pixels = RgbaImage::from_fn(width, height, |x, y| {
        let level = |v: u32| u8::try_from(v.min(255)).unwrap_or(u8::MAX);
        let fine = ((x / 3 + y / 2) % 2) * 40;
        Rgba([level(x * 2 + fine), level(y * 3 + 30), level(160 - fine), 255])
    });
    DynamicImage::ImageRgba8(pixels)
}

fn recipes() -> Vec<Vec<Adjust>> {
    let crop = Adjust::Crop(Crop::new(0.1, 0.2, 0.7, 0.9));
    vec![
        vec![],
        vec![Adjust::Exposure(40), Adjust::Contrast(30), Adjust::Shadows(50)],
        vec![Adjust::Highlights(-40), Adjust::Midtones(20), Adjust::Levels(20, 230)],
        vec![Adjust::Saturation(60), Adjust::Warmth(40)],
        vec![Adjust::Saturation(-100), Adjust::Finish(Finish::Sepia)],
        vec![Adjust::Finish(Finish::BlackWhite), Adjust::Lucky],
        vec![crop.clone(), Adjust::Straighten(70)],
        vec![Adjust::Sharpen(60)],
        vec![Adjust::Straighten(-40), crop, Adjust::Exposure(20), Adjust::Sharpen(30)],
        vec![Adjust::Curve(Curve::new([[64, 40], [192, 220]])), Adjust::Contrast(-20)],
        vec![Adjust::Neutral(Some(Neutral::new(1300, 800))), Adjust::Exposure(10)],
    ]
}

/// The mean and largest difference of any channel.
fn compared(one: &RgbaImage, other: &RgbaImage) -> (f64, u8) {
    let pairs = one.as_raw().iter().zip(other.as_raw());
    let differences: Vec<u8> = pairs.map(|(a, b)| a.abs_diff(*b)).collect();
    let sum: u32 = differences.iter().map(|&d| u32::from(d)).sum();
    let count = f64::from(u32::try_from(differences.len()).unwrap_or(u32::MAX).max(1));
    (f64::from(sum) / count, differences.into_iter().max().unwrap_or(0))
}

/// Every check that draws, one after another on one card.
// WHY: Windows' software renderer crashed when tests running together each opened a card
#[test]
fn the_graphics_card_draws_each_check_in_turn() {
    let Some(gpu) = card() else { return };
    the_graphics_card_draws_what_the_cpu_draws(&gpu);
    the_graphics_card_draws_a_deep_photo_as_the_cpu_does(&gpu);
    the_graphics_card_shrinks_as_the_cpu_does(&gpu);
}

fn the_graphics_card_draws_what_the_cpu_draws(gpu: &Gpu) {
    let image = detailed(96, 64);
    let photo = gpu.upload(&image.to_rgba8()).expect("uploaded");
    for adjusts in recipes() {
        drawn_alike((gpu, &photo), &image, &adjusts);
    }
}

/// That the card draws the photo developed by these adjustments as the
/// CPU does, near enough.
fn drawn_alike((gpu, photo): (&Gpu, &Photo), image: &DynamicImage, adjusts: &[Adjust]) {
    let develop = recipe(adjusts);
    let cpu = developed(image, &develop, None);
    let drawn = developed_on(gpu, photo, image, &develop, None).expect("drawn");
    let (mean, most) = compared(&cpu, &drawn);
    assert_eq!(cpu.dimensions(), drawn.dimensions(), "{adjusts:?}");
    assert!(mean < 0.25 && most <= 4, "{adjusts:?}: mean {mean}, most {most}");
}

/// A photo of 16 bits a channel, dark and finely stepped, as a raw
/// file or a 10-bit HEIC is.
fn deep(width: u32, height: u32) -> DynamicImage {
    let pixels = Deep::from_fn(width, height, |x, y| {
        let level = |v: u32| u16::try_from(v.min(65_535)).unwrap_or(u16::MAX);
        Rgba([level(x * 97 + 900), level(y * 131 + 1500), level(6000 - x * 31), u16::MAX])
    });
    DynamicImage::ImageRgba16(pixels)
}

fn the_graphics_card_draws_a_deep_photo_as_the_cpu_does(gpu: &Gpu) {
    let image = deep(96, 64);
    let photo = gpu.upload_picture(&image).expect("uploaded");
    assert_eq!(photo.bytes(), 96 * 64 * 8, "at its depth");
    for adjusts in recipes() {
        drawn_alike((gpu, &photo), &image, &[adjusts.as_slice(), &[Adjust::Exposure(60)]].concat());
    }
}

fn the_graphics_card_shrinks_as_the_cpu_does(gpu: &Gpu) {
    let image = gradient(400, 240);
    let photo = gpu.upload(&image.to_rgba8()).expect("uploaded");
    for adjusts in recipes() {
        let develop = recipe(&adjusts);
        let cpu = developed(&image, &develop, Some(100));
        let drawn = developed_on(gpu, &photo, &image, &develop, Some(100)).expect("drawn");
        let (mean, most) = compared(&cpu, &drawn);
        assert_eq!(cpu.dimensions(), drawn.dimensions(), "{adjusts:?}");
        assert!(mean < 1.0 && most <= 6, "{adjusts:?}: mean {mean}, most {most}");
    }
    let spot = Spot::new(0.5, 0.5, 0.1).expect("spot");
    let red_eye = recipe(&[Adjust::AddRedEye(spot)]);
    assert!(developed_on(gpu, &photo, &image, &red_eye, None).is_none(), "left to the CPU");
    let grainy = recipe(&[Adjust::Effect(Effect::Grain(30))]);
    assert!(developed_on(gpu, &photo, &image, &grainy, None).is_none(), "effects as well");
}

#[test]
fn effects_follow_tone_and_grain_comes_last() {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(60, 40, Rgba([128; 4])));
    let framed = recipe(&[Adjust::Effect(Effect::Vignette(-80)), Adjust::Exposure(30)]);
    let drawn = developed(&image, &framed, None);
    let (corner, middle) = (drawn.get_pixel(0, 0).0[0], drawn.get_pixel(30, 20).0[0]);
    assert!(corner < 128 && middle > 128, "corner {corner}, middle {middle}");
    let grainy = recipe(&[Adjust::Effect(Effect::Grain(80)), Adjust::Sharpen(100)]);
    let drawn = developed(&image, &grainy, None);
    let most = drawn.pixels().map(|p| p.0[0].abs_diff(128)).max();
    assert!(most.is_some_and(|m| (1..=40).contains(&m)), "grain is not sharpened: {most:?}");
}

#[test]
fn deep_photos_keep_their_fine_levels_and_byte_photos_round_once() {
    let fine = image::ImageBuffer::<image::Rgb<u16>, Vec<u16>>::from_fn(512, 4, |x, _| {
        let level = 20_000 + u16::try_from(x).unwrap_or(0);
        image::Rgb([level, level, level])
    });
    let brighter = recipe(&[Adjust::Exposure(20), Adjust::Contrast(20)]);
    let deep = developed_deep(&DynamicImage::ImageRgb16(fine), &brighter, None);
    let reds: std::collections::BTreeSet<u16> = deep.pixels().map(|p| p.0[0]).collect();
    assert!(reds.len() > 400, "512 steps within three byte levels stay {}", reds.len());
    let shallow = developed_deep(&gradient(64, 16), &brighter, None);
    let between = shallow.pixels().filter(|p| p.0[0] % 257 != 0).count();
    assert!(between > 64 * 8, "levels between bytes are kept: {between}");
    let narrowed = developed(&gradient(64, 16), &brighter, None);
    assert_eq!(narrowed, super::narrowed(&shallow), "rounded once, at the end");
}

#[test]
fn an_untouched_photo_is_only_scaled() {
    let image = gradient(400, 200);
    let same = developed(&image, &Develop::default(), None);
    assert_eq!(same, image.to_rgba8());
    let small = developed(&image, &Develop::default(), Some(100));
    assert_eq!(small.dimensions(), (100, 50));
    assert_eq!(developed(&image, &Develop::default(), Some(1000)).dimensions(), (400, 200));
}

#[test]
fn crops_keep_their_detail_when_scaled() {
    let crop = Crop::new(0.0, 0.0, 0.5, 0.5);
    let develop = recipe(&[Adjust::Crop(crop)]);
    let cropped = developed(&gradient(400, 200), &develop, None);
    assert_eq!(cropped.dimensions(), (200, 100));
    assert_eq!(cropped.get_pixel(0, 0), gradient(400, 200).to_rgba8().get_pixel(0, 0));
    let fitted = developed(&gradient(1200, 600), &develop, Some(300));
    assert_eq!(fitted.dimensions(), (300, 150), "the crop fills the side, not a quarter");
}

#[test]
fn straightening_keeps_the_size_and_fills_every_corner() {
    let develop = recipe(&[Adjust::Straighten(80)]);
    let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(120, 80, Rgba([90; 4])));
    let turned = developed(&image, &develop, None);
    assert_eq!(turned.dimensions(), (120, 80));
    assert!(turned.pixels().all(|p| p.0 == [90; 4]), "no empty corners");
    let both = recipe(&[Adjust::Straighten(-30), Adjust::Crop(Crop::new(0.1, 0.1, 0.6, 0.9))]);
    assert_eq!(developed(&gradient(200, 100), &both, None).dimensions(), (100, 80));
}

#[test]
fn a_turned_picture_steps_to_the_pixels_each_would_be_looked_up_at() {
    let both = recipe(&[Adjust::Straighten(-55), Adjust::Crop(Crop::new(0.1, 0.05, 0.8, 0.9))]);
    let pixels = gradient(97, 61).into_rgba16();
    let mapping = both.mapping(97.0, 61.0);
    let size = both.shape(97.0, 61.0);
    let size = (pixel_count(size.0), pixel_count(size.1));
    let stepped = turned(&pixels, &mapping, size);
    let looked_up = bent(&pixels, &both, &mapping, size);
    assert_eq!(stepped.dimensions(), looked_up.dimensions());
    let apart = stepped.as_raw().iter().zip(looked_up.as_raw()).map(|(a, b)| a.abs_diff(*b));
    assert!(apart.max().is_some_and(|most| most <= 1), "the same to rounding");
}

#[test]
fn tone_and_finish_change_the_pixels() {
    let image = gradient(64, 16);
    let bright = developed(&image, &recipe(&[Adjust::Exposure(60)]), None);
    assert!(bright.get_pixel(10, 0).0[0] > image.to_rgba8().get_pixel(10, 0).0[0]);
    let mono = developed(&image, &recipe(&[Adjust::Finish(Finish::BlackWhite)]), None);
    assert!(mono.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
    let auto = developed(&image, &recipe(&[Adjust::AutoContrast(true)]), None);
    let lightest = auto.pixels().map(|p| p.0[0]).max();
    assert!(lightest > Some(240));
    assert_eq!(levels(&image.to_rgba16())[0].iter().sum::<u32>(), 64 * 16);
}

#[test]
fn red_eye_spots_lose_their_red_only_inside() {
    let mut pixels = RgbaImage::from_pixel(100, 100, Rgba([220, 40, 40, 255]));
    pixels.put_pixel(50, 52, Rgba([30, 30, 30, 255]));
    let spot = Spot::new(0.5, 0.5, 0.1).expect("spot");
    let image = DynamicImage::ImageRgba8(pixels);
    let fixed = developed(&image, &recipe(&[Adjust::AddRedEye(spot)]), None);
    assert!(fixed.get_pixel(50, 50).0[0] < 60, "the pupil is no longer red");
    assert_eq!(fixed.get_pixel(5, 5).0, [220, 40, 40, 255], "outside is untouched");
    assert_eq!(fixed.get_pixel(50, 52).0, [30, 30, 30, 255], "dark pixels stay");
}

#[test]
fn sharpening_raises_edge_contrast() {
    let pixels = RgbaImage::from_fn(40, 10, |x, _| Rgba([if x < 20 { 60 } else { 180 }; 4]));
    let image = DynamicImage::ImageRgba8(pixels);
    let sharp = developed(&image, &recipe(&[Adjust::Sharpen(100)]), None);
    assert!(sharp.get_pixel(18, 5).0[0] < 60 && sharp.get_pixel(21, 5).0[0] > 180);
    assert_eq!(sharp.get_pixel(0, 5).0[0], 60, "flat areas stay");
}

#[test]
fn the_blur_spreads_a_dot_evenly_and_keeps_flat_areas() {
    let mut pixels = RgbaImage::from_pixel(9, 9, Rgba([100, 100, 100, 200]));
    pixels.put_pixel(4, 4, Rgba([255, 255, 255, 200]));
    let blurred = narrowed(&soft(&widened(&pixels)));
    let at = |x, y| blurred.get_pixel(x, y).0[0];
    assert!(at(4, 4) < 255 && at(4, 4) > at(5, 4) && at(5, 4) > at(6, 4));
    assert_eq!((at(3, 4), at(4, 3), at(4, 5)), (at(5, 4), at(5, 4), at(5, 4)), "even");
    assert_eq!((at(0, 0), blurred.get_pixel(4, 4).0[3]), (100, 200), "flat, alpha kept");
    assert_eq!(soft(&Deep::new(0, 3)).dimensions(), (0, 3));
    let line = Deep::from_pixel(1, 1, Rgba([7, 8, 9, 10]));
    assert_eq!(soft(&line).get_pixel(0, 0).0, [7, 8, 9, 10], "one pixel blurs to itself");
}

fn flat(level: u8) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_pixel(80, 60, Rgba([level, level, level, 255])))
}

#[test]
fn lens_corrections_bend_and_lighten_the_picture() {
    let photo = detailed(80, 60);
    let plain = developed(&photo, &Develop::default(), None);
    for optic in [Optic::Distortion(60), Optic::Vertical(-50), Optic::Horizontal(40)] {
        let bent = developed(&photo, &recipe(&[Adjust::Optic(optic.clone())]), None);
        assert_eq!(bent.dimensions(), plain.dimensions(), "{optic:?}");
        assert!(compared(&bent, &plain).0 > 1.0, "{optic:?}");
    }
    let lighter = developed(&flat(100), &recipe(&[Adjust::Optic(Optic::Vignetting(80))]), None);
    assert!(lighter.get_pixel(0, 0).0[0] > 130, "the corners lightened");
    assert!(lighter.get_pixel(40, 30).0[0] <= 101, "the middle as it was");
    assert_eq!(lighter.get_pixel(0, 0).0[3], 255);
}

#[test]
fn fringe_corrections_move_red_and_blue_against_green() {
    // WHY: big enough that the fringe, a fraction of a pixel, shows
    let edge = DynamicImage::ImageRgba8(RgbaImage::from_fn(800, 600, |x, _| {
        let level = if x < 700 { 40 } else { 220 };
        Rgba([level, level, level, 255])
    }));
    let fixed = developed(&edge, &recipe(&[Adjust::Optic(Optic::RedFringe(100))]), None);
    let row: Vec<[u8; 4]> = (690..710).map(|x| fixed.get_pixel(x, 300).0).collect();
    assert!(row.iter().any(|p| p[0].abs_diff(p[1]) > 20), "red no longer lines up");
    assert!(row.iter().all(|p| p[1] == p[2]), "blue left with green");
}

#[test]
fn colour_bands_white_balance_and_detail_tools_draw_on_the_cpu() {
    let photo = detailed(80, 60);
    let plain = developed(&photo, &Develop::default(), None);
    let tools = [
        vec![Adjust::Band(0, Part::Hue, 80), Adjust::Band(5, Part::Saturation, -100)],
        vec![Adjust::Neutral(Neutral::picked([200.0, 160.0, 120.0]))],
        vec![Adjust::Noise(80)],
        vec![Adjust::Clarity(80)],
        vec![Adjust::Dehaze(60)],
    ];
    for adjusts in tools {
        let drawn = developed(&photo, &recipe(&adjusts), None);
        assert!(compared(&drawn, &plain).0 > 0.5, "{adjusts:?}");
    }
}

#[test]
fn a_picked_colour_is_made_grey() {
    let warm = DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 8, Rgba([200, 160, 120, 255])));
    let balanced = recipe(&[Adjust::Neutral(Neutral::picked([200.0, 160.0, 120.0]))]);
    let [r, g, b, _] = developed(&warm, &balanced, None).get_pixel(4, 4).0;
    assert!(r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2, "{r} {g} {b}");
}

#[test]
fn noise_is_reduced_less_on_a_small_preview() {
    let photo = detailed(200, 150);
    let denoised = recipe(&[Adjust::Noise(100)]);
    let full = developed(&photo, &denoised, None);
    let small = developed(&photo, &denoised, Some(50));
    assert_eq!(small.dimensions(), (50, 38));
    assert!(
        full.width() == 200
            && compared(&full, &developed(&photo, &Develop::default(), None)).0 > 1.0
    );
    let scale = shrunk_by(&photo, &denoised, &Deep::new(50, 38));
    assert!((scale - 0.25).abs() < 1e-9);
    assert!((shrunk_by(&photo, &denoised, &Deep::new(400, 300)) - 1.0).abs() < 1e-9);
}
