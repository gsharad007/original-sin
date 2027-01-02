//! The effects, drawn on the developed picture by the CPU: soft focus and
//! glow, then the colour looks, then the vignette, and last grain.

use sin_cast::NearestFrom;

use super::chain::Tool;
use super::detail::{Field, gaussian};
use super::tile::{Tile, recoloured};
use crate::channels::paired;

pub(super) mod looks;

/// The colours of the small copy blurred by a Gaussian of `sigma` pixels.
fn blurred(small: &Tile, sigma: f32) -> Field<3> {
    let soft = small.rgb.each_ref().map(|plane| gaussian(plane, small.width(), sigma));
    Field::new(soft, small.width())
}

/// How far a point is from the middle: 0 there, 1 at the corners.
fn from_middle((x, y): (f32, f32), (width, height): (f32, f32)) -> f32 {
    distance((x / width, y / height), (0.5, 0.5)) * std::f32::consts::SQRT_2
}

/// How far apart two points are.
// WHY: hypot also keeps clear of overflow, which no distance on a picture nears, at five times the cost
pub(super) fn distance(one: (f32, f32), other: (f32, f32)) -> f32 {
    squares((one.0 - other.0, one.1 - other.1)).sqrt()
}

fn squares((across, down): (f32, f32)) -> f32 {
    across.mul_add(across, down * down)
}

pub(super) fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * 2.0f32.mul_add(-t, 3.0)
}

/// Sharp in the middle, blurring towards the edges.
pub(super) struct SoftFocus(Field<3>);

impl SoftFocus {
    /// More blur the more `amount`, for the picture `small` is a copy of.
    pub(super) fn new(amount: u8, small: &Tile) -> Option<Self> {
        let share = 0.012 * (0.3 + f32::from(amount) / 100.0);
        (amount > 0).then(|| Self(blurred(small, shortest(small) * share)))
    }
}

impl Tool for SoftFocus {
    fn work(&self, tile: &mut Tile) {
        let size = extent(tile.whole);
        self.0.over(tile, |place, rgb, soft| {
            let weight = smoothstep(0.15, 0.9, from_middle(place, size));
            paired(rgb, soft, |level, around| (around - level).mul_add(weight, level))
        });
    }
}

/// The light parts bleeding softly into their surroundings.
pub(super) struct Glow {
    soft: Field<3>,
    strength: f32,
}

impl Glow {
    /// Glow by `amount` of the picture `small` is a copy of.
    pub(super) fn new(amount: u8, small: &Tile) -> Option<Self> {
        let strength = f32::from(amount) / 100.0 * 0.75;
        (amount > 0).then(|| Self { soft: blurred(small, shortest(small) * 0.02), strength })
    }
}

/// A level with the light round it, darkened, thrown on it as by a second
/// projector, as far as `strength` says.
fn lit(level: f32, around: f32, strength: f32) -> f32 {
    let light = around * around / 255.0;
    let screen = 255.0 - (255.0 - level) * (255.0 - light) / 255.0;
    (screen - level).mul_add(strength, level)
}

impl Tool for Glow {
    fn work(&self, tile: &mut Tile) {
        self.soft.over(tile, |_, rgb, soft| {
            paired(rgb, soft, |level, around| lit(level, around, self.strength))
        });
    }
}

fn extent(size: (u32, u32)) -> (f32, f32) {
    (f32::nearest_from(size.0), f32::nearest_from(size.1))
}

fn shortest(tile: &Tile) -> f32 {
    f32::nearest_from(tile.whole.0.min(tile.whole.1))
}

/// Film grain: each pixel lightened or darkened a little, by a pattern
/// that is the same each time the photo is drawn.
pub(super) struct Grain(f32);

impl Grain {
    pub(super) fn new(amount: u8) -> Option<Self> {
        (amount > 0).then(|| Self(f32::from(amount) / 100.0 * 40.0))
    }
}

/// A colour with all its levels moved alike.
fn lifted([r, g, b]: [f32; 3], by: f32) -> [f32; 3] {
    [r + by, g + by, b + by]
}

impl Tool for Grain {
    fn work(&self, tile: &mut Tile) {
        let (left, top) = tile.part.corner;
        let columns = tile.columns();
        let mut shifts = Vec::new();
        for (row, y) in tile.rows().zip(top..) {
            shifts.clear();
            shifts.extend((left..).map(|x| noise(x, y) * self.0).take(columns.len()));
            recoloured(row, (&columns, [&shifts]), |_, rgb, [shift]| lifted(rgb, shift));
        }
    }
}

/// A number from -1 to 1 for the pixel at column `x` and row `y`, most
/// often near zero.
fn noise(x: u32, y: u32) -> f32 {
    let mut hash = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2C1B_3C6D);
    hash ^= hash >> 12;
    hash = hash.wrapping_mul(0x297A_2D39);
    hash ^= hash >> 15;
    let (low, high) = (f32::nearest_from(hash & 0xFFFF), f32::nearest_from(hash >> 16));
    (low + high) / 65_535.0 - 1.0
}

#[cfg(test)]
mod tests;
