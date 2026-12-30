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
use image::{DynamicImage, GenericImageView as _, ImageBuffer, Pixel, Primitive, Rgba, RgbaImage};
use rayon::prelude::*;
use sin_cast::{NearestFrom, SaturatingFrom, pixel_count};
use sin_catalog::develop::{Bands, Develop, Grade, Lens, Levels, Mapping, Spot};
use sin_gpu::{Gpu, Photo, Plan};

use crate::channels::{between, paired};

mod sharpen;
use sharpen::sharpened;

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
#[must_use]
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
#[must_use]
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
#[must_use]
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
    let needed = needed(image.dimensions(), recipe, side?)?;
    crate::scale::fitted(image, needed)
}

/// How long the longest side of a camera picture of this size need be, for
/// the part of it the recipe shows to fill `side`, unless it is no longer.
#[must_use]
pub fn needed((width, height): (u32, u32), recipe: &Develop, side: u32) -> Option<u32> {
    let (width, height) = (f64::from(width), f64::from(height));
    if width < 1.0 || height < 1.0 {
        return None;
    }
    let mapping = recipe.mapping(width, height);
    let [left, top, right, bottom] = mapping.crop();
    let shown = ((right - left) * width).max((bottom - top) * height);
    let factor = f64::from(side) * mapping.zoom() / shown;
    (factor < 1.0).then(|| pixel_count(width.max(height) * factor))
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
    let (out_width, out_height) = (pixel_count(out_width), pixel_count(out_height));
    let apart = recipe.optics.reads_apart();
    if mapping.is_plain() && !apart {
        let [left, top, ..] = mapping.crop();
        let (x, y) =
            (pixel_count(left.mul_add(width, 1.0)) - 1, pixel_count(top.mul_add(height, 1.0)) - 1);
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
    by_rows(size, |y, line| {
        let first = (down.0.mul_add(y, origin.0) - 0.5, down.1.mul_add(y, origin.1) - 0.5);
        for (pixel, column) in line.iter_mut().zip(0_u32..) {
            let x = f64::from(column) + 0.5;
            *pixel = blended(pixels, step.0.mul_add(x, first.0), step.1.mul_add(x, first.1));
        }
    })
}

/// A picture of `size` whose every pixel is `read` at its middle, given
/// as fractions.
fn resampled(size: (u32, u32), read: impl Fn((f64, f64)) -> [u16; 4] + Sync) -> Deep {
    by_rows(size, |y, line| {
        for (column, pixel) in line.iter_mut().enumerate() {
            *pixel = read((centre(column, size.0), y));
        }
    })
}

/// A picture of `size` whose rows are filled by `fill` on every core, each
/// given the middle of its row as a fraction.
fn by_rows(size: (u32, u32), fill: impl Fn(f64, &mut [[u16; 4]]) + Sync) -> Deep {
    let mut out = Deep::new(size.0, size.1);
    out.par_chunks_mut(4 * usize::try_from(size.0).unwrap_or(1))
        .enumerate()
        .for_each(|(row, line)| fill(centre(row, size.1), line.as_chunks_mut::<4>().0));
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
#[must_use]
pub fn bilinear<L: Level>(pixels: &ImageBuffer<Rgba<L>, Vec<L>>, x: f64, y: f64) -> [f64; 4]
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let ((last_x, last_y), (x, y)) = held(pixels.dimensions(), (x, y));
    let (x0, y0) = (pixel_count(x.floor() + 1.0) - 1, pixel_count(y.floor() + 1.0) - 1);
    let (x1, y1) = ((x0 + 1).min(last_x), (y0 + 1).min(last_y));
    let at = |column, row| pixels.get_pixel(column, row).0.map(Level::level);
    mixed([[at(x0, y0), at(x1, y0)], [at(x0, y1), at(x1, y1)]], (x.fract(), y.fract()))
}

/// The last column and row of a picture of `size`, and the point held
/// inside them.
fn held((width, height): (u32, u32), (x, y): (f64, f64)) -> ((u32, u32), (f64, f64)) {
    let last = (width - 1, height - 1);
    (last, (x.clamp(0.0, f64::from(last.0)), y.clamp(0.0, f64::from(last.1))))
}

/// The four colours round a point, upper pair then lower, blended by how
/// far across and down it is between them.
fn mixed([upper, lower]: [[[f64; 4]; 2]; 2], (fx, fy): (f64, f64)) -> [f64; 4] {
    between(between(upper[0], upper[1], fx), between(lower[0], lower[1], fx), fy)
}

/// As [`bilinear`], on 16-bit pixels read straight from their buffer.
#[inline]
fn blended(pixels: &Deep, x: f64, y: f64) -> [u16; 4] {
    let ((last_x, last_y), (x, y)) = held(pixels.dimensions(), (x, y));
    let (x0, y0) = (usize::saturating_from(x), usize::saturating_from(y));
    let (x1, y1) = (
        (x0 + 1).min(usize::saturating_from(last_x)),
        (y0 + 1).min(usize::saturating_from(last_y)),
    );
    let width = usize::saturating_from(last_x) + 1;
    let all = pixels.as_raw().as_chunks::<4>().0;
    let at = |column: usize, row: usize| {
        all.get(row * width + column).copied().unwrap_or_default().map(f64::from)
    };
    mixed([[at(x0, y0), at(x1, y0)], [at(x0, y1), at(x1, y1)]], (x.fract(), y.fract())).map(clamped)
}

/// A value on the 16-bit scale, clamped and rounded.
fn clamped(value: f64) -> u16 {
    u16::saturating_from(value.clamp(0.0, 65_535.0).round())
}

/// Hands `touch` each pixel whose middle is inside the circle, with its
/// offset from the centre in pixels and its distance as a share of the
/// radius.
fn each_in_circle(
    pixels: &mut Deep,
    ((cx, cy), radius): ((f64, f64), f64),
    mut touch: impl FnMut(&mut [u16; 4], (f64, f64), f64),
) {
    let span = |middle: f64, limit: u32| {
        let low = pixel_count((middle - radius).max(0.0) + 1.0) - 1;
        low..pixel_count(middle + radius + 1.0).min(limit)
    };
    for py in span(cy, pixels.height()) {
        for px in span(cx, pixels.width()) {
            let offset = (f64::from(px) + 0.5 - cx, f64::from(py) + 0.5 - cy);
            let distance = offset.0.hypot(offset.1) / radius;
            if distance < 1.0 {
                touch(&mut pixels.get_pixel_mut(px, py).0, offset, distance);
            }
        }
    }
}

/// Takes the red out of the pupils inside one spot, fading out at its rim.
fn fix_red_eye(pixels: &mut Deep, spot: Spot) {
    let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let [x, y, radius] = spot.parts();
    let (cx, cy, radius) = (x * width, y * height, radius * width.min(height));
    each_in_circle(pixels, ((cx, cy), radius), |pixel, _, distance| {
        *pixel = without_red(*pixel, ((1.0 - distance) / 0.3).min(1.0));
    });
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
            let [r, g, b, _] = *pixel;
            let toned = paired(tables.each_ref(), [r, g, b], |table, value| {
                table.get(usize::from(value)).copied().unwrap_or(value)
            });
            let toned = if neutral { toned } else { graded(&grade, toned) };
            let done = bands.map_or(toned, |bands| banded(bands, toned));
            pixel.iter_mut().zip(done).for_each(|(slot, value)| *slot = value);
        }
    });
}

/// Each colour moved as its band of hues says.
fn banded(bands: &Bands, rgb: [u16; 3]) -> [u16; 3] {
    bands
        .apply(rgb.map(|value| f32::nearest_from(value.level())))
        .map(|level| u16::of(f64::from(level)))
}

/// Saturation, warmth and the finish, on 16-bit levels.
fn graded(grade: &Grade, rgb: [u16; 3]) -> [u16; 3] {
    let levels = rgb.map(|value| f32::nearest_from(value.level()));
    grade.apply_levels(levels).map(|level| u16::of(f64::from(level)))
}

/// How many pixels sit at each 8-bit level of red, green and blue.
#[must_use]
pub fn levels(pixels: &Deep) -> Levels {
    let counted = pixels.par_chunks(BATCH).map(|batch| {
        let mut found = [[0; 256]; 3];
        for pixel in batch.as_chunks::<4>().0 {
            for (channel, &level) in found.iter_mut().zip(pixel) {
                channel.get_mut(usize::from(level / 257)).into_iter().for_each(|n| *n += 1);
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

fn byte(value: f64) -> u8 {
    u8::saturating_from(value.clamp(0.0, 255.0).round())
}

/// A level from 0 to 255 as a 16-bit channel.
fn deep(level: f64) -> u16 {
    u16::saturating_from((level * 257.0).clamp(0.0, 65_535.0).round())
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

#[cfg(test)]
mod tests;
