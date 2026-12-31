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

mod camera;
mod chain;
mod detail;
mod effects;
mod local;
mod mend;
mod red_eye;
mod reshape;
mod sharpen;
mod tile;
mod tone;

pub use chain::Drawing;
pub use tile::Part;

use image::{DynamicImage, GenericImageView as _, ImageBuffer, Pixel, Primitive, Rgba, RgbaImage};
use sin_cast::{SaturatingFrom, pixel_count};
use sin_catalog::develop::{Develop, Levels};
use sin_gpu::{Gpu, Photo, Plan};

use crate::channels::between;

/// Pixels of 16 bits a channel, as the CPU edits them.
pub type Deep = ImageBuffer<Rgba<u16>, Vec<u16>>;

/// A channel of 8 or 16 bits, read and written on the scale of 0 to 255
/// that the edits are worked out on, with fractions.
pub trait Level: Primitive + Send + Sync {
    /// The level from 0 to 255.
    fn level(self) -> f32;
    /// The channel for a level from 0 to 255, clamped and rounded.
    fn of(level: f32) -> Self;
}

impl Level for u8 {
    fn level(self) -> f32 {
        f32::from(self)
    }

    fn of(level: f32) -> Self {
        Self::saturating_from(level.clamp(0.0, 255.0) + 0.5)
    }
}

impl Level for u16 {
    fn level(self) -> f32 {
        f32::from(self) / 257.0
    }

    fn of(level: f32) -> Self {
        Self::saturating_from((level * 257.0).clamp(0.0, 65_535.0) + 0.5)
    }
}

/// The photo as its recipe says, scaled down to fit in a square of `side`
/// when one is given. Never enlarged.
pub fn developed(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> RgbaImage {
    if recipe.is_untouched() {
        let small = prescaled(image, recipe, side);
        return small.map_or_else(|| image.to_rgba8(), DynamicImage::into_rgba8);
    }
    Drawing::new(image, recipe, side).whole()
}

/// As [`developed`], at 16 bits a channel, for a copy that keeps them.
#[must_use]
pub fn developed_deep(image: &DynamicImage, recipe: &Develop, side: Option<u32>) -> Deep {
    Drawing::new(image, recipe, side).whole()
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
    gpu.develop(photo, &Plan::new(recipe, photo.size(), side, &counted(image, recipe))?)
}

/// How many pixels sit at each level, for a recipe that asks for it.
fn counted(image: &DynamicImage, recipe: &Develop) -> Levels {
    let is_asked = recipe.auto_contrast || recipe.auto_colour;
    if is_asked { tone::levels_of(&chain::measured(image, recipe)) } else { [[0; 256]; 3] }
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
    let at = |column, row| pixels.get_pixel(column, row).0.map(|level| f64::from(level.level()));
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

#[cfg(test)]
mod tests;
