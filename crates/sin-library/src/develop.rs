//! Applies an edit recipe to pixels.
//!
//! Red-eye and patches first, then straightening, the crop and the lens
//! corrections, then noise reduction and dehazing, tone and colour,
//! clarity, local adjustments, the effects and sharpening. The CPU
//! works at 16 bits a channel throughout, whatever the photo's depth, and
//! rounds once at the end, so edits on edits do not band, and a photo of
//! more than 8 bits can keep them. The recipe itself is pure and lives in
//! the catalog; the photo's file is only ever read. A graphics card can
//! draw the same at 8 bits for the screen, but red-eye, patches, local
//! adjustments, the effects and the detail and lens tools, from a copy of
//! the photo kept on it.

mod detail;
mod effects;
mod local;
mod mend;

use image::imageops;
use image::{DynamicImage, ImageBuffer, Pixel, Primitive, Rgba, RgbaImage};
use rayon::prelude::*;
use sin_catalog::develop::{Bands, Develop, Grade, Lens, Levels, Mapping, Spot};
use sin_gpu::{Gpu, Photo, Plan};

/// Pixels of 16 bits a channel, as the CPU edits them.
pub type Deep = ImageBuffer<Rgba<u16>, Vec<u16>>;

/// Pixels handed to one worker at a time.
const BATCH: usize = 4 * 4096;

/// The side of the small copy whose levels steer the automatic fixes when
/// the card draws.
const LEVELS_SIDE: u32 = 512;

/// A channel of 8 or 16 bits, read and written on the scale of 0 to 255
/// that the edits are worked out on, with fractions.
pub trait Level: Primitive + Send + Sync {
    /// The level from 0 to 255.
    fn level(self) -> f64;
    /// The channel for a level from 0 to 255, clamped and rounded.
    fn of(level: f64) -> Self;
}

impl Level for u8 {
    fn level(self) -> f64 {
        f64::from(self)
    }

    fn of(level: f64) -> Self {
        byte(level)
    }
}

impl Level for u16 {
    fn level(self) -> f64 {
        f64::from(self) / 257.0
    }

    fn of(level: f64) -> Self {
        deep(level)
    }
}

/// The photo as its recipe says, scaled down to fit in a square of `side`
/// when one is given. Never enlarged.
pub fn developed(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> RgbaImage {
    if recipe.is_untouched() {
        let small = prescaled(image, recipe, side);
        return small.map_or_else(|| image.to_rgba8(), DynamicImage::into_rgba8);
    }
    narrowed(&developed_deep(image, recipe, side))
}

/// As [`developed`], at 16 bits a channel, for a copy that keeps them.
pub fn developed_deep(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> Deep {
    let mut pixels = deepened(image, recipe, side);
    if recipe.is_untouched() || pixels.width() == 0 || pixels.height() == 0 {
        return pixels;
    }
    for spot in &recipe.red_eye {
        fix_red_eye(&mut pixels, *spot);
    }
    for patch in &recipe.patches {
        mend::mend(&mut pixels, *patch);
    }
    let pixels = fit(reshaped(pixels, recipe), side);
    let scale = shrunk_by(image, recipe, &pixels);
    finished(pixels, recipe, scale)
}

/// The reshaped picture, `scale` times its full size, toned, adjusted and
/// finished.
fn finished(mut pixels: Deep, recipe: &Develop, scale: f64) -> Deep {
    detail::denoise(&mut pixels, recipe.noise, scale);
    detail::dehaze(&mut pixels, recipe.dehaze);
    tone(&mut pixels, recipe);
    detail::clarify(&mut pixels, recipe.clarity);
    local::apply(&mut pixels, recipe);
    effects::apply(&mut pixels, recipe);
    let mut pixels = sharpened(pixels, recipe.sharpen);
    effects::grain(&mut pixels, recipe.effects.grain);
    pixels
}

/// 16-bit pixels rounded to 8 bits.
pub fn narrowed(pixels: &Deep) -> RgbaImage {
    let bytes: Vec<u8> = pixels
        .as_raw()
        .par_iter()
        .map(|&value| u8::try_from((u32::from(value) + 128) / 257).unwrap_or(u8::MAX))
        .collect();
    RgbaImage::from_raw(pixels.width(), pixels.height(), bytes).unwrap_or_default()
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
    levels(&reshaped(deepened(image, recipe, Some(LEVELS_SIDE)), recipe))
}

/// The camera picture at 16 bits, scaled down as [`prescaled`] says.
fn deepened(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> Deep {
    prescaled(image, recipe, side).map_or_else(|| image.to_rgba16(), DynamicImage::into_rgba16)
}

/// The camera picture scaled down until the part that will be shown is
/// just big enough for `side`, or `None` when it is no bigger already.
fn prescaled(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> Option<DynamicImage> {
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let side = side.filter(|_| width > 0.0 && height > 0.0)?;
    let mapping = recipe.mapping(width, height);
    let [left, top, right, bottom] = mapping.crop();
    let shown = ((right - left) * width).max((bottom - top) * height);
    let factor = f64::from(side) * mapping.zoom() / shown;
    (factor < 1.0).then_some(())?;
    crate::scale::fitted(image, whole(width.max(height) * factor))
}

/// How much smaller `pixels` are than the developed photo at full size.
fn shrunk_by(image: &DynamicImage, recipe: &Develop, pixels: &Deep) -> f64 {
    let (full, _) = recipe.shape(f64::from(image.width()), f64::from(image.height()));
    if full < 1.0 { 1.0 } else { (f64::from(pixels.width()) / full).min(1.0) }
}

fn fit(pixels: Deep, side: Option<u32>) -> Deep {
    match side {
        Some(side) => crate::picture::fitted(DynamicImage::ImageRgba16(pixels), side).into_rgba16(),
        None => pixels,
    }
}

/// Straightened, cropped and corrected for the lens: each output pixel is
/// looked up on the camera picture and blended from its four neighbours.
/// The picture is given back as it is, or only cropped, when nothing more
/// is asked for.
fn reshaped(pixels: Deep, recipe: &Develop) -> Deep {
    let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let mapping = recipe.mapping(width, height);
    let (out_width, out_height) = recipe.shape(width, height);
    let (out_width, out_height) = (whole(out_width), whole(out_height));
    let apart = recipe.optics.reads_apart();
    if mapping.is_plain() && !apart {
        let [left, top, ..] = mapping.crop();
        let (x, y) = (whole(left.mul_add(width, 1.0)) - 1, whole(top.mul_add(height, 1.0)) - 1);
        return cropped(pixels, (x, y), (out_width, out_height));
    }
    if !apart && mapping.is_unbent() {
        return turned(&pixels, &mapping, (out_width, out_height));
    }
    bent(&pixels, recipe, &mapping, (out_width, out_height))
}

/// [`reshaped`] for a picture bent by the lens or perspective corrections,
/// each pixel looked up afresh.
fn bent(pixels: &Deep, recipe: &Develop, mapping: &Mapping, size: (u32, u32)) -> Deep {
    let apart = recipe.optics.reads_apart();
    let reading = recipe.optics.reading((f64::from(pixels.width()), f64::from(pixels.height())));
    resampled(size, |point| {
        let (sx, sy) = mapping.source(point);
        if apart {
            lensed(pixels, reading.lens((sx, sy)), (sx, sy))
        } else {
            blended(pixels, sx - 0.5, sy - 0.5)
        }
    })
}

/// [`reshaped`] for a picture only turned and cropped. Where each pixel is
/// read from then moves by the same step along a row, so it is stepped
/// rather than worked out afresh for every pixel.
fn turned(pixels: &Deep, mapping: &Mapping, size: (u32, u32)) -> Deep {
    let origin = mapping.source((0.0, 0.0));
    let towards = |point| {
        let (x, y) = mapping.source(point);
        (x - origin.0, y - origin.1)
    };
    let (across, down) = (towards((1.0, 0.0)), towards((0.0, 1.0)));
    let step = (across.0 / f64::from(size.0), across.1 / f64::from(size.0));
    let mut out = Deep::new(size.0, size.1);
    out.par_chunks_mut(4 * usize::try_from(size.0).unwrap_or(1)).enumerate().for_each(
        |(row, line)| {
            let y = centre(row, size.1);
            let first = (down.0.mul_add(y, origin.0) - 0.5, down.1.mul_add(y, origin.1) - 0.5);
            for (pixel, column) in line.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
                let x = f64::from(column) + 0.5;
                *pixel = blended(pixels, step.0.mul_add(x, first.0), step.1.mul_add(x, first.1));
            }
        },
    );
    out
}

/// A picture of `size` whose every pixel is `read` at its middle, given
/// as fractions.
fn resampled(size: (u32, u32), read: impl Fn((f64, f64)) -> [u16; 4] + Sync) -> Deep {
    let mut out = Deep::new(size.0, size.1);
    out.par_chunks_mut(4 * usize::try_from(size.0).unwrap_or(1)).enumerate().for_each(
        |(row, line)| {
            let y = centre(row, size.1);
            for (column, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *pixel = read((centre(column, size.0), y));
            }
        },
    );
    out
}

/// A point of the camera picture read through the lens corrections: red
/// and blue from nearer the middle or further out than green, to close
/// colour fringes, and all lightened or darkened against vignetting.
fn lensed(pixels: &Deep, lens: Lens, (x, y): (f64, f64)) -> [u16; 4] {
    let (cx, cy) = (f64::from(pixels.width()) / 2.0, f64::from(pixels.height()) / 2.0);
    let at = |scale: f64| {
        bilinear(pixels, (x - cx).mul_add(scale, cx) - 0.5, (y - cy).mul_add(scale, cy) - 0.5)
    };
    let middle = at(1.0);
    let (red, blue) = (at(lens.red)[0], at(lens.blue)[2]);
    let light = lens.light;
    [red * light, middle[1] * light, blue * light, middle[3]].map(u16::of)
}

/// The part of the picture `size` across from `corner`: the picture itself
/// when that is all of it.
fn cropped(pixels: Deep, corner: (u32, u32), size: (u32, u32)) -> Deep {
    if (corner, size) == ((0, 0), pixels.dimensions()) {
        return pixels;
    }
    imageops::crop_imm(&pixels, corner.0, corner.1, size.0, size.1).to_image()
}

/// The middle of pixel `index` of `count`, as a fraction.
fn centre(index: usize, count: u32) -> f64 {
    (f64::from(u32::try_from(index).unwrap_or(u32::MAX)) + 0.5) / f64::from(count)
}

/// The colour at a point between pixel centres, blended from its four
/// neighbours, on the scale of 0 to 255.
pub(crate) fn bilinear<L: Level>(pixels: &ImageBuffer<Rgba<L>, Vec<L>>, x: f64, y: f64) -> [f64; 4]
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let (last_x, last_y) = (pixels.width() - 1, pixels.height() - 1);
    let (x, y) = (x.clamp(0.0, f64::from(last_x)), y.clamp(0.0, f64::from(last_y)));
    let (fx, fy) = (x.fract(), y.fract());
    let (x0, y0) = (whole(x.floor() + 1.0) - 1, whole(y.floor() + 1.0) - 1);
    let (x1, y1) = ((x0 + 1).min(last_x), (y0 + 1).min(last_y));
    let at = |column, row| pixels.get_pixel(column, row).0.map(Level::level);
    let (top_left, top_right) = (at(x0, y0), at(x1, y0));
    let (bottom_left, bottom_right) = (at(x0, y1), at(x1, y1));
    std::array::from_fn(|channel| {
        let upper = (top_right[channel] - top_left[channel]).mul_add(fx, top_left[channel]);
        let lower =
            (bottom_right[channel] - bottom_left[channel]).mul_add(fx, bottom_left[channel]);
        (lower - upper).mul_add(fy, upper)
    })
}

/// As [`bilinear`], on 16-bit pixels read straight from their buffer.
#[inline]
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped first")]
fn blended(pixels: &Deep, x: f64, y: f64) -> [u16; 4] {
    let (last_x, last_y) = (pixels.width() - 1, pixels.height() - 1);
    let (x, y) = (x.clamp(0.0, f64::from(last_x)), y.clamp(0.0, f64::from(last_y)));
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (x.fract(), y.fract());
    let (x1, y1) = ((x0 + 1).min(last_x as usize), (y0 + 1).min(last_y as usize));
    let width = last_x as usize + 1;
    let all = pixels.as_raw().as_chunks::<4>().0;
    let at = |column: usize, row: usize| all[row * width + column].map(f64::from);
    let (top_left, top_right, bottom_left, bottom_right) =
        (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|channel| {
        let upper = (top_right[channel] - top_left[channel]).mul_add(fx, top_left[channel]);
        let lower =
            (bottom_right[channel] - bottom_left[channel]).mul_add(fx, bottom_left[channel]);
        clamped((lower - upper).mul_add(fy, upper))
    })
}

/// A value on the 16-bit scale, clamped and rounded.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped first")]
const fn clamped(value: f64) -> u16 {
    value.clamp(0.0, 65_535.0).round() as u16
}

/// Takes the red out of the pupils inside one spot, fading out at its rim.
fn fix_red_eye(pixels: &mut Deep, spot: Spot) {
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

fn without_red([r, g, b, a]: [u16; 4], weight: f64) -> [u16; 4] {
    let (red, green, blue) = (r.level(), g.level(), b.level());
    if red < 40.0 || red < 1.3 * green.max(blue) {
        return [r, g, b, a];
    }
    let dark = f64::midpoint(green, blue) * 0.9;
    [u16::of((dark - red).mul_add(weight, red)), g, b, a]
}

fn tone(pixels: &mut Deep, recipe: &Develop) {
    if recipe.tone_is_untouched() {
        return;
    }
    let automatic = recipe.auto_contrast || recipe.auto_colour;
    let tables = recipe.deep_tables(&if automatic { levels(pixels) } else { [[0; 256]; 3] });
    let grade = recipe.grade();
    let neutral = grade.is_neutral();
    let bands = (!recipe.bands.is_none()).then_some(&recipe.bands);
    pixels.par_chunks_mut(BATCH).for_each(|batch| {
        for pixel in batch.as_chunks_mut::<4>().0 {
            let toned: [u16; 3] = std::array::from_fn(|c| tables[c][usize::from(pixel[c])]);
            let toned = if neutral { toned } else { graded(&grade, toned) };
            pixel[..3].copy_from_slice(&bands.map_or(toned, |bands| banded(bands, toned)));
        }
    });
}

/// Each colour moved as its band of hues says.
#[expect(clippy::cast_possible_truncation, reason = "levels from 0 to 255 fit in an f32")]
fn banded(bands: &Bands, rgb: [u16; 3]) -> [u16; 3] {
    bands.apply(rgb.map(|value| value.level() as f32)).map(|level| u16::of(f64::from(level)))
}

/// Saturation, warmth and the finish, on 16-bit levels.
#[expect(clippy::cast_possible_truncation, reason = "levels from 0 to 255 fit in an f32")]
fn graded(grade: &Grade, rgb: [u16; 3]) -> [u16; 3] {
    let levels = rgb.map(|value| value.level() as f32);
    grade.apply_levels(levels).map(|level| u16::of(f64::from(level)))
}

/// How many pixels sit at each 8-bit level of red, green and blue.
pub fn levels(pixels: &Deep) -> Levels {
    let counted = pixels.par_chunks(BATCH).map(|batch| {
        let mut found = [[0; 256]; 3];
        for pixel in batch.as_chunks::<4>().0 {
            for (channel, &level) in found.iter_mut().zip(&pixel[..3]) {
                channel[usize::from(level / 257)] += 1;
            }
        }
        found
    });
    counted.reduce(
        || [[0; 256]; 3],
        |mut all, some| {
            for (total, part) in all.as_flattened_mut().iter_mut().zip(some.as_flattened()) {
                *total += part;
            }
            all
        },
    )
}

/// An unsharp mask: each pixel pushed away from its blurred surroundings.
fn sharpened(mut pixels: Deep, amount: u8) -> Deep {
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
                *value = clamped((level - f64::from(blur)).mul_add(strength, level));
            }
        }
    });
    pixels
}

/// A Gaussian of about 1.2 pixels, in 256ths, which sums to 256.
const SOFT: [u32; 7] = [4, 21, 60, 86, 60, 21, 4];

/// The pixels blurred a little: across each row, then down each column,
/// a whole row at a time so that the work runs in order through memory.
/// Alpha is blurred too; only the colour is used.
fn soft(pixels: &Deep) -> Deep {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 {
        return pixels.clone();
    }
    let row = 4 * usize::try_from(width).unwrap_or(1);
    let mut across = pixels.clone();
    across.par_chunks_mut(row).zip(pixels.par_chunks(row)).for_each(|(out, line)| {
        let padded = padded(line);
        weighed((0..SOFT.len()).map(|tap| &padded[4 * tap..]), out);
    });
    let rows = usize::try_from(height).unwrap_or(1);
    let (mut down, source) = (across.clone(), across.as_raw());
    down.par_chunks_mut(row).enumerate().for_each(|(y, out)| {
        let line = |tap: usize| (y + tap).saturating_sub(3).min(rows - 1);
        weighed((0..SOFT.len()).map(|tap| &source[line(tap) * row..][..row]), out);
    });
    down
}

/// A row of pixels with its first and last repeated three times beyond its
/// ends, so that every tap of [`SOFT`] reads a pixel.
fn padded(line: &[u16]) -> Vec<u16> {
    let (first, last) = (&line[..4], &line[line.len() - 4..]);
    [first, first, first, line, last, last, last].concat()
}

/// [`SOFT`] laid over seven lines of values, one a tap, into `out`.
fn weighed<'a>(lines: impl Iterator<Item = &'a [u16]>, out: &mut [u16]) {
    let mut sums = vec![0_u32; out.len()];
    for (line, weight) in lines.zip(SOFT) {
        for (sum, &level) in sums.iter_mut().zip(line) {
            *sum += weight * u32::from(level);
        }
    }
    for (value, sum) in out.iter_mut().zip(sums) {
        *value = u16::try_from((sum + 128) / 256).unwrap_or(u16::MAX);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
const fn byte(value: f64) -> u8 {
    value.clamp(0.0, 255.0).round() as u8
}

/// A level from 0 to 255 as a 16-bit channel.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=65535 first"
)]
const fn deep(level: f64) -> u16 {
    (level * 257.0).clamp(0.0, 65_535.0).round() as u16
}

/// 8-bit pixels widened to 16 bits, for testing a step.
#[cfg(test)]
fn widened(pixels: &RgbaImage) -> Deep {
    DynamicImage::ImageRgba8(pixels.clone()).into_rgba16()
}

/// Runs a step on 8-bit pixels at 16 bits, as the pipeline does.
#[cfg(test)]
fn on_bytes(pixels: &mut RgbaImage, step: impl FnOnce(&mut Deep)) {
    let mut deep = widened(pixels);
    step(&mut deep);
    *pixels = narrowed(&deep);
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
    use sin_catalog::develop::{Adjust, Crop, Curve, Effect, Finish, Neutral, Optic, Part};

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

    /// A photo of 16 bits a channel, dark and finely stepped, as a raw
    /// file or a 10-bit HEIC is.
    fn deep(width: u32, height: u32) -> DynamicImage {
        let pixels = Deep::from_fn(width, height, |x, y| {
            let level = |v: u32| u16::try_from(v.min(65_535)).unwrap_or(u16::MAX);
            Rgba([level(x * 97 + 900), level(y * 131 + 1500), level(6000 - x * 31), u16::MAX])
        });
        DynamicImage::ImageRgba16(pixels)
    }

    #[test]
    fn the_graphics_card_draws_a_deep_photo_as_the_cpu_does() {
        let Some(gpu) = card() else { return };
        let image = deep(96, 64);
        let photo = gpu.upload_picture(&image).expect("uploaded");
        assert_eq!(photo.bytes(), 96 * 64 * 8, "at its depth");
        for adjusts in recipes() {
            let develop = recipe(&[adjusts.as_slice(), &[Adjust::Exposure(60)]].concat());
            let cpu = developed(&image, &develop, None);
            let drawn = developed_on(&gpu, &photo, &image, &develop, None).expect("drawn");
            let (mean, most) = compared(&cpu, &drawn);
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
        let size = (whole(size.0), whole(size.1));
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
        // A sharp upright edge near the right side, big enough that the
        // fringe, a fraction of a pixel, shows.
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
        let warm =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 8, Rgba([200, 160, 120, 255])));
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
}
