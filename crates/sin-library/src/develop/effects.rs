//! The effects, drawn on the developed picture by the CPU: soft focus and
//! glow, then the colour looks, then the vignette. Grain is laid on last,
//! after sharpening, so that it is not sharpened itself.

use image::{RgbaImage, imageops};
use rayon::prelude::*;
use sin_catalog::develop::{Develop, Effects, Tint, hue_colour};

use super::{bilinear, byte};

/// How much red, green and blue count towards a grey.
const LUMA: [f64; 3] = [0.299, 0.587, 0.114];

/// Every effect but grain.
pub(super) fn apply(pixels: &mut RgbaImage, recipe: &Develop) {
    let effects = recipe.effects;
    if effects.is_none() || pixels.width() == 0 || pixels.height() == 0 {
        return;
    }
    if effects.soft_focus > 0 {
        soft_focus(pixels, effects.soft_focus);
    }
    if effects.glow > 0 {
        glow(pixels, effects.glow);
    }
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let focal = effects.focal.map(|spot| recipe.placed_circle(spot, size));
    let look = Look::new(&effects, focal, size);
    if !look.is_plain() {
        each(pixels, |x, y, pixel| look.apply(x, y, pixel));
    }
}

/// Changes every pixel, many rows at a time, knowing where each one is.
pub(super) fn each(pixels: &mut RgbaImage, change: impl Fn(f64, f64, &mut [u8; 4]) + Sync) {
    let row = 4 * usize::try_from(pixels.width()).unwrap_or(1);
    pixels.par_chunks_mut(row.max(1)).enumerate().for_each(|(y, line)| {
        let y = f64::from(u32::try_from(y).unwrap_or(u32::MAX)) + 0.5;
        for (pixel, x) in line.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
            change(f64::from(x) + 0.5, y, pixel);
        }
    });
}

/// The picture blurred by a Gaussian of `sigma` pixels. Wide blurs are
/// made on a smaller copy and read back smoothly, which looks the same and
/// takes a fraction of the time.
struct Blur {
    small: RgbaImage,
    factor: f64,
}

impl Blur {
    #[expect(clippy::cast_possible_truncation, reason = "a blur radius in pixels")]
    fn new(pixels: &RgbaImage, sigma: f64) -> Self {
        let factor = (sigma / 3.0).floor().clamp(1.0, 16.0);
        let small = if factor > 1.0 { shrunk(pixels, factor) } else { pixels.clone() };
        Self { small: imageops::fast_blur(&small, (sigma / factor) as f32), factor }
    }

    fn at(&self, x: f64, y: f64) -> [u8; 4] {
        bilinear(&self.small, x / self.factor - 0.5, y / self.factor - 0.5)
    }
}

/// Each block of `factor` by `factor` pixels averaged into one, many rows
/// at a time. Blocks at the right and bottom edges may be smaller.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small whole factor")]
fn shrunk(pixels: &RgbaImage, factor: f64) -> RgbaImage {
    let step = factor as u32;
    let (width, height) = (pixels.width().div_ceil(step), pixels.height().div_ceil(step));
    let mut small = RgbaImage::new(width, height);
    let row = 4 * usize::try_from(width).unwrap_or(1);
    small.par_chunks_mut(row.max(1)).enumerate().for_each(|(y, line)| {
        let y = u32::try_from(y).unwrap_or(u32::MAX);
        for (pixel, x) in line.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
            *pixel = block(pixels, (x * step, y * step), step);
        }
    });
    small
}

/// The mean of the block of `step` pixels each way from `corner`.
fn block(pixels: &RgbaImage, (left, top): (u32, u32), step: u32) -> [u8; 4] {
    let (right, bottom) = ((left + step).min(pixels.width()), (top + step).min(pixels.height()));
    let mut sums = [0_u64; 4];
    for y in top..bottom {
        for x in left..right {
            for (sum, &level) in sums.iter_mut().zip(&pixels.get_pixel(x, y).0) {
                *sum += u64::from(level);
            }
        }
    }
    let count = u64::from((right - left) * (bottom - top)).max(1);
    sums.map(|sum| u8::try_from((sum + count / 2) / count).unwrap_or(u8::MAX))
}

/// How far a point is from the middle: 0 there, 1 at the corners.
fn from_middle(x: f64, y: f64, (width, height): (f64, f64)) -> f64 {
    let (dx, dy) = (x / width - 0.5, y / height - 0.5);
    dx.hypot(dy) / 0.5_f64.hypot(0.5)
}

pub(super) fn smoothstep(low: f64, high: f64, value: f64) -> f64 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * 2.0f64.mul_add(-t, 3.0)
}

/// Sharp in the middle, blurring towards the edges; more blur the more
/// `amount`.
fn soft_focus(pixels: &mut RgbaImage, amount: u8) {
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let sigma = size.0.min(size.1) * 0.012 * (0.3 + f64::from(amount) / 100.0);
    let blur = Blur::new(pixels, sigma);
    each(pixels, |x, y, pixel| {
        let weight = smoothstep(0.15, 0.9, from_middle(x, y, size));
        let soft = blur.at(x, y);
        for (value, &around) in pixel[..3].iter_mut().zip(&soft[..3]) {
            let level = f64::from(*value);
            *value = byte((f64::from(around) - level).mul_add(weight, level));
        }
    });
}

/// The light parts bleed softly into their surroundings.
fn glow(pixels: &mut RgbaImage, amount: u8) {
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let blur = Blur::new(pixels, size.0.min(size.1) * 0.02);
    let strength = f64::from(amount) / 100.0 * 0.75;
    each(pixels, |x, y, pixel| {
        let soft = blur.at(x, y);
        for (value, &around) in pixel[..3].iter_mut().zip(&soft[..3]) {
            let (level, light) = (f64::from(*value), f64::from(around).powi(2) / 255.0);
            let screen = 255.0 - (255.0 - level) * (255.0 - light) / 255.0;
            *value = byte((screen - level).mul_add(strength, level));
        }
    });
}

/// The colour looks and the vignette, worked out once for every pixel.
struct Look {
    filter: Option<[f64; 3]>,
    tint: Option<([f64; 3], f64)>,
    focal: Option<[f64; 3]>,
    vignette: f64,
    size: (f64, f64),
}

impl Look {
    fn new(effects: &Effects, focal: Option<[f64; 3]>, size: (f64, f64)) -> Self {
        let filter = effects.filter.map(|hue| {
            let colour = hue_colour(hue);
            std::array::from_fn(|c| LUMA[c] * (0.15 + colour[c]))
        });
        Self {
            filter,
            tint: effects.tint.map(tint),
            focal: focal.filter(|circle| circle[2] > 0.0),
            vignette: f64::from(effects.vignette) / 100.0,
            size,
        }
    }

    fn is_plain(&self) -> bool {
        self.filter.is_none()
            && self.tint.is_none()
            && self.focal.is_none()
            && self.vignette.abs() < f64::EPSILON
    }

    fn apply(&self, x: f64, y: f64, pixel: &mut [u8; 4]) {
        let mut rgb = [pixel[0], pixel[1], pixel[2]].map(f64::from);
        if let Some(weights) = self.filter {
            rgb = [grey(rgb, weights); 3];
        }
        if let Some((colour, strength)) = self.tint {
            let tinted = tinted(grey(rgb, LUMA) / 255.0, colour);
            rgb = std::array::from_fn(|c| (tinted[c] - rgb[c]).mul_add(strength, rgb[c]));
        }
        if let Some([cx, cy, radius]) = self.focal {
            let away = smoothstep(0.8 * radius, 1.2 * radius, (x - cx).hypot(y - cy));
            let level = grey(rgb, LUMA);
            rgb = rgb.map(|value| (level - value).mul_add(away, value));
        }
        let fall = self.vignette * 0.85 * smoothstep(0.35, 1.0, from_middle(x, y, self.size));
        for (slot, value) in pixel[..3].iter_mut().zip(rgb) {
            *slot = byte(faded(value, fall));
        }
    }
}

/// A level darkened towards black by a negative `fall`, or lightened
/// towards white by a positive one.
fn faded(value: f64, fall: f64) -> f64 {
    if fall < 0.0 { value * (1.0 + fall) } else { (255.0 - value).mul_add(fall, value) }
}

/// A tint's colour, softened to a middle tone, and its strength.
fn tint(tint: Tint) -> ([f64; 3], f64) {
    let colour = hue_colour(tint.hue()).map(|c| 0.5f64.mul_add(c, 0.25));
    (colour, f64::from(tint.strength()) / 100.0)
}

/// A grey level of `light`, from 0 to 1, washed in `colour`: black stays
/// black, white stays white, and the middle takes the colour.
fn tinted(light: f64, colour: [f64; 3]) -> [f64; 3] {
    colour.map(|c| {
        let mixed = if light < 0.5 {
            2.0 * light * c
        } else {
            (2.0 * (1.0 - light)).mul_add(-(1.0 - c), 1.0)
        };
        mixed * 255.0
    })
}

fn grey(rgb: [f64; 3], weights: [f64; 3]) -> f64 {
    let total: f64 = weights.iter().sum();
    rgb.iter().zip(weights).map(|(value, weight)| value * weight).sum::<f64>() / total
}

/// Film grain: each pixel lightened or darkened a little, by a pattern
/// that is the same each time the photo is drawn.
pub(super) fn grain(pixels: &mut RgbaImage, amount: u8) {
    if amount == 0 {
        return;
    }
    let strength = f64::from(amount) / 100.0 * 40.0;
    each(pixels, |x, y, pixel| {
        let shift = noise(x, y) * strength;
        for value in &mut pixel[..3] {
            *value = byte(f64::from(*value) + shift);
        }
    });
}

/// A number from -1 to 1 for the pixel centred at `(x, y)`, most often
/// near zero.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel centres are small and positive"
)]
fn noise(x: f64, y: f64) -> f64 {
    let (x, y) = (x as u32, y as u32);
    let mut hash = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2C1B_3C6D);
    hash ^= hash >> 12;
    hash = hash.wrapping_mul(0x297A_2D39);
    hash ^= hash >> 15;
    let (low, high) = (f64::from(hash & 0xFFFF), f64::from(hash >> 16));
    (low + high) / 65_535.0 - 1.0
}

#[cfg(test)]
mod tests;
