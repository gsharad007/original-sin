//! Applies an edit recipe to pixels.
//!
//! Red-eye and patches first, then straightening and the crop, then tone
//! and colour, then local adjustments, the effects and sharpening. The recipe itself is pure
//! and lives in the catalog; the photo's file is only ever read. A
//! graphics card can draw the same, but red-eye, patches, local
//! adjustments and the effects, from a copy of the photo kept on it.

mod effects;
mod local;
mod mend;

use image::imageops;
use image::{DynamicImage, RgbaImage};
use rayon::prelude::*;
use sin_catalog::develop::{Develop, Levels, Spot};
use sin_gpu::{Gpu, Photo, Plan};

/// Pixels handed to one worker at a time.
const BATCH: usize = 4 * 4096;

/// The side of the small copy whose levels steer the automatic fixes when
/// the card draws.
const LEVELS_SIDE: u32 = 512;

/// The photo as its recipe says, scaled down to fit in a square of `side`
/// when one is given. Never enlarged.
pub fn developed(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> RgbaImage {
    let mut pixels = prescaled(image, recipe, side);
    if recipe.is_untouched() || pixels.width() == 0 || pixels.height() == 0 {
        return pixels;
    }
    for spot in &recipe.red_eye {
        fix_red_eye(&mut pixels, *spot);
    }
    for patch in &recipe.patches {
        mend::mend(&mut pixels, *patch);
    }
    let mut pixels = fit(reshaped(&pixels, recipe), side);
    tone(&mut pixels, recipe);
    local::apply(&mut pixels, recipe);
    effects::apply(&mut pixels, recipe);
    let mut pixels = sharpened(pixels, recipe.sharpen);
    effects::grain(&mut pixels, recipe.effects.grain);
    pixels
}

/// As [`developed`], drawn on the graphics card from `photo`, the same
/// picture as `image` already on it. `None` when the card cannot draw the
/// recipe, or failed: then the CPU should.
pub fn developed_on(
    gpu: &Gpu,
    photo: &Photo,
    image: &DynamicImage,
    recipe: &Develop,
    side: Option<u32>,
) -> Option<RgbaImage> {
    let automatic = recipe.auto_contrast || recipe.auto_colour;
    let levels = if automatic { shown_levels(image, recipe) } else { [[0; 256]; 3] };
    gpu.develop(photo, &Plan::new(recipe, photo.size(), side, &levels)?)
}

/// The counts of the part of the photo shown, from a small copy.
fn shown_levels(image: &DynamicImage, recipe: &Develop) -> Levels {
    let small = prescaled(image, recipe, Some(LEVELS_SIDE));
    levels(&reshaped(&small, recipe))
}

/// The camera picture scaled down until the part that will be shown is
/// just big enough for `side`.
fn prescaled(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> RgbaImage {
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let Some(side) = side.filter(|_| width > 0.0 && height > 0.0) else {
        return image.to_rgba8();
    };
    let mapping = recipe.mapping(width, height);
    let [left, top, right, bottom] = mapping.crop();
    let shown = ((right - left) * width).max((bottom - top) * height);
    let factor = f64::from(side) * mapping.zoom() / shown;
    if factor >= 1.0 {
        return image.to_rgba8();
    }
    let target = whole(width.max(height) * factor);
    crate::scale::fitted(image, target).map_or_else(|| image.to_rgba8(), DynamicImage::into_rgba8)
}

fn fit(pixels: RgbaImage, side: Option<u32>) -> RgbaImage {
    match side {
        Some(side) => crate::picture::fitted(DynamicImage::ImageRgba8(pixels), side).into_rgba8(),
        None => pixels,
    }
}

/// Straightened and cropped: each output pixel is looked up on the camera
/// picture and blended from its four neighbours.
fn reshaped(pixels: &RgbaImage, recipe: &Develop) -> RgbaImage {
    let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let mapping = recipe.mapping(width, height);
    let (out_width, out_height) = recipe.shape(width, height);
    let (out_width, out_height) = (whole(out_width), whole(out_height));
    if mapping.is_level() {
        let [left, top, ..] = mapping.crop();
        let (x, y) = (whole(left.mul_add(width, 1.0)) - 1, whole(top.mul_add(height, 1.0)) - 1);
        return imageops::crop_imm(pixels, x, y, out_width, out_height).to_image();
    }
    let mut out = RgbaImage::new(out_width, out_height);
    out.par_chunks_mut(4 * usize::try_from(out_width).unwrap_or(1)).enumerate().for_each(
        |(row, line)| {
            let y = centre(row, out_height);
            for (column, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (sx, sy) = mapping.source((centre(column, out_width), y));
                pixel.copy_from_slice(&bilinear(pixels, sx - 0.5, sy - 0.5));
            }
        },
    );
    out
}

/// The middle of pixel `index` of `count`, as a fraction.
fn centre(index: usize, count: u32) -> f64 {
    (f64::from(u32::try_from(index).unwrap_or(u32::MAX)) + 0.5) / f64::from(count)
}

pub(crate) fn bilinear(pixels: &RgbaImage, x: f64, y: f64) -> [u8; 4] {
    let (last_x, last_y) = (pixels.width() - 1, pixels.height() - 1);
    let (x, y) = (x.clamp(0.0, f64::from(last_x)), y.clamp(0.0, f64::from(last_y)));
    let (fx, fy) = (x.fract(), y.fract());
    let (x0, y0) = (whole(x.floor() + 1.0) - 1, whole(y.floor() + 1.0) - 1);
    let (x1, y1) = ((x0 + 1).min(last_x), (y0 + 1).min(last_y));
    let at = |column, row| pixels.get_pixel(column, row).0.map(f64::from);
    let (top_left, top_right) = (at(x0, y0), at(x1, y0));
    let (bottom_left, bottom_right) = (at(x0, y1), at(x1, y1));
    std::array::from_fn(|channel| {
        let upper = (top_right[channel] - top_left[channel]).mul_add(fx, top_left[channel]);
        let lower =
            (bottom_right[channel] - bottom_left[channel]).mul_add(fx, bottom_left[channel]);
        byte((lower - upper).mul_add(fy, upper))
    })
}

/// Takes the red out of the pupils inside one spot, fading out at its rim.
fn fix_red_eye(pixels: &mut RgbaImage, spot: Spot) {
    let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let [x, y, radius] = spot.parts();
    let (cx, cy, radius) = (x * width, y * height, radius * width.min(height));
    let span = |middle: f64, limit: u32| {
        let low = whole((middle - radius).max(0.0) + 1.0) - 1;
        low..whole(middle + radius + 1.0).min(limit)
    };
    for py in span(cy, pixels.height()) {
        for px in span(cx, pixels.width()) {
            let offset = (f64::from(px) + 0.5 - cx).hypot(f64::from(py) + 0.5 - cy) / radius;
            if offset < 1.0 {
                let pixel = pixels.get_pixel_mut(px, py);
                pixel.0 = without_red(pixel.0, ((1.0 - offset) / 0.3).min(1.0));
            }
        }
    }
}

fn without_red([r, g, b, a]: [u8; 4], weight: f64) -> [u8; 4] {
    let (red, green, blue) = (f64::from(r), f64::from(g), f64::from(b));
    if red < 40.0 || red < 1.3 * green.max(blue) {
        return [r, g, b, a];
    }
    let dark = f64::midpoint(green, blue) * 0.9;
    [byte((dark - red).mul_add(weight, red)), g, b, a]
}

fn tone(pixels: &mut RgbaImage, recipe: &Develop) {
    if recipe.tone_is_untouched() {
        return;
    }
    let tables = recipe.tables(&levels(pixels));
    let grade = recipe.grade();
    let neutral = grade.is_neutral();
    pixels.par_chunks_mut(BATCH).for_each(|batch| {
        for pixel in batch.as_chunks_mut::<4>().0 {
            let toned: [u8; 3] = std::array::from_fn(|c| tables[c][usize::from(pixel[c])]);
            pixel[..3].copy_from_slice(&if neutral { toned } else { grade.apply(toned) });
        }
    });
}

/// How many pixels sit at each level of red, green and blue.
pub fn levels(pixels: &RgbaImage) -> Levels {
    let mut found = [[0; 256]; 3];
    for pixel in pixels.pixels() {
        for (channel, &level) in found.iter_mut().zip(&pixel.0[..3]) {
            channel[usize::from(level)] += 1;
        }
    }
    found
}

/// An unsharp mask: each pixel pushed away from its blurred surroundings.
fn sharpened(mut pixels: RgbaImage, amount: u8) -> RgbaImage {
    if amount == 0 {
        return pixels;
    }
    let blurred = soft(&pixels);
    let strength = f64::from(amount) / 50.0;
    pixels.par_chunks_mut(BATCH).zip(blurred.par_chunks(BATCH)).for_each(|(batch, soft)| {
        for (pixel, around) in batch.as_chunks_mut::<4>().0.iter_mut().zip(soft.as_chunks::<4>().0)
        {
            for (value, &blur) in pixel[..3].iter_mut().zip(&around[..3]) {
                let level = f64::from(*value);
                *value = byte((level - f64::from(blur)).mul_add(strength, level));
            }
        }
    });
    pixels
}

/// A Gaussian of about 1.2 pixels, in 256ths, which sums to 256.
const SOFT: [u32; 7] = [4, 21, 60, 86, 60, 21, 4];

/// The pixels blurred a little: across each row, then down each column,
/// many rows at a time. Alpha is kept.
fn soft(pixels: &RgbaImage) -> RgbaImage {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 {
        return pixels.clone();
    }
    let across = pass(pixels, |x, y, k| (x.saturating_add(k).saturating_sub(3).min(width - 1), y));
    pass(&across, |x, y, k| (x, y.saturating_add(k).saturating_sub(3).min(height - 1)))
}

/// One pass of [`SOFT`], with `from` saying where tap `k` of pixel `(x, y)`
/// reads.
fn pass(pixels: &RgbaImage, from: impl Fn(u32, u32, u32) -> (u32, u32) + Sync) -> RgbaImage {
    let mut out = pixels.clone();
    let row = 4 * usize::try_from(pixels.width()).unwrap_or(1);
    out.par_chunks_mut(row.max(1)).enumerate().for_each(|(y, line)| {
        let y = u32::try_from(y).unwrap_or(u32::MAX);
        for (pixel, x) in line.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
            let mut sums = [0_u32; 3];
            for (k, weight) in (0_u32..).zip(SOFT) {
                let (sx, sy) = from(x, y, k);
                let tap = pixels.get_pixel(sx, sy).0;
                for (sum, level) in sums.iter_mut().zip(tap) {
                    *sum += weight * u32::from(level);
                }
            }
            for (value, sum) in pixel.iter_mut().zip(sums) {
                *value = u8::try_from((sum + 128) / 256).unwrap_or(u8::MAX);
            }
        }
    });
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
const fn byte(value: f64) -> u8 {
    value.clamp(0.0, 255.0).round() as u8
}

/// A count of pixels, at least one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the u32 range first"
)]
fn whole(value: f64) -> u32 {
    value.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};
    use sin_catalog::develop::{Adjust, Crop, Curve, Effect, Finish};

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

    #[test]
    fn the_graphics_card_draws_what_the_cpu_draws() {
        let Some(gpu) = card() else { return };
        let image = detailed(96, 64);
        let photo = gpu.upload(&image.to_rgba8()).expect("uploaded");
        for adjusts in recipes() {
            let develop = recipe(&adjusts);
            let cpu = developed(&image, &develop, None);
            let drawn = developed_on(&gpu, &photo, &image, &develop, None).expect("drawn");
            let (mean, most) = compared(&cpu, &drawn);
            assert_eq!(cpu.dimensions(), drawn.dimensions(), "{adjusts:?}");
            assert!(mean < 0.25 && most <= 4, "{adjusts:?}: mean {mean}, most {most}");
        }
    }

    #[test]
    fn the_graphics_card_shrinks_as_the_cpu_does() {
        let Some(gpu) = card() else { return };
        let image = gradient(400, 240);
        let photo = gpu.upload(&image.to_rgba8()).expect("uploaded");
        for adjusts in recipes() {
            let develop = recipe(&adjusts);
            let cpu = developed(&image, &develop, Some(100));
            let drawn = developed_on(&gpu, &photo, &image, &develop, Some(100)).expect("drawn");
            let (mean, most) = compared(&cpu, &drawn);
            assert_eq!(cpu.dimensions(), drawn.dimensions(), "{adjusts:?}");
            assert!(mean < 1.0 && most <= 6, "{adjusts:?}: mean {mean}, most {most}");
        }
        let spot = Spot::new(0.5, 0.5, 0.1).expect("spot");
        let red_eye = recipe(&[Adjust::AddRedEye(spot)]);
        assert!(developed_on(&gpu, &photo, &image, &red_eye, None).is_none(), "left to the CPU");
        let grainy = recipe(&[Adjust::Effect(Effect::Grain(30))]);
        assert!(developed_on(&gpu, &photo, &image, &grainy, None).is_none(), "effects as well");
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
    fn tone_and_finish_change_the_pixels() {
        let image = gradient(64, 16);
        let bright = developed(&image, &recipe(&[Adjust::Exposure(60)]), None);
        assert!(bright.get_pixel(10, 0).0[0] > image.to_rgba8().get_pixel(10, 0).0[0]);
        let mono = developed(&image, &recipe(&[Adjust::Finish(Finish::BlackWhite)]), None);
        assert!(mono.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
        let auto = developed(&image, &recipe(&[Adjust::AutoContrast(true)]), None);
        let lightest = auto.pixels().map(|p| p.0[0]).max();
        assert!(lightest > Some(240));
        assert_eq!(levels(&image.to_rgba8())[0].iter().sum::<u32>(), 64 * 16);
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
        let blurred = soft(&pixels);
        let at = |x, y| blurred.get_pixel(x, y).0[0];
        assert!(at(4, 4) < 255 && at(4, 4) > at(5, 4) && at(5, 4) > at(6, 4));
        assert_eq!((at(3, 4), at(4, 3), at(4, 5)), (at(5, 4), at(5, 4), at(5, 4)), "even");
        assert_eq!((at(0, 0), blurred.get_pixel(4, 4).0[3]), (100, 200), "flat, alpha kept");
        assert_eq!(soft(&RgbaImage::new(0, 3)).dimensions(), (0, 3));
        let line = RgbaImage::from_pixel(1, 1, Rgba([7, 8, 9, 10]));
        assert_eq!(soft(&line).get_pixel(0, 0).0, [7, 8, 9, 10], "one pixel blurs to itself");
    }
}
