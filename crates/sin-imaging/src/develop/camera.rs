//! The camera picture, read a row at a time whatever its depth.

use std::borrow::Cow;
use std::iter::repeat;

use image::{DynamicImage, ImageBuffer, Pixel};
use rayon::prelude::*;
use sin_cast::SaturatingFrom;
use sin_catalog::develop::Develop;

use super::tile::Apart;
use super::{Deep, Level, mend, red_eye};

/// The camera picture, red-eye and patches already put right.
pub(super) struct Camera<'a>(Cow<'a, DynamicImage>);

impl<'a> Camera<'a> {
    pub(super) fn new(picture: Cow<'a, DynamicImage>, recipe: &Develop) -> Self {
        let read = Self(readable(picture));
        if recipe.red_eye.is_empty() && recipe.patches.is_empty() {
            return read;
        }
        Self(Cow::Owned(DynamicImage::ImageRgba16(put_right(deepened(&read.0), recipe))))
    }

    pub(super) fn picture(&self) -> &DynamicImage {
        &self.0
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (self.0.width(), self.0.height())
    }

    /// Whether it can be seen through.
    pub(super) fn is_clear(&self) -> bool {
        self.0.color().has_alpha()
    }

    /// The levels of the pixels from column `left` of row `row` on, in
    /// `out`. Past an edge, the pixels at the edge carry on.
    pub(super) fn read(&self, (left, row): (i64, i64), out: impl Row) {
        match self.picture() {
            DynamicImage::ImageRgb8(picture) => carried(line(picture, row), left, out, opaque),
            DynamicImage::ImageRgba8(picture) => carried(line(picture, row), left, out, clear),
            DynamicImage::ImageRgb16(picture) => carried(line(picture, row), left, out, opaque),
            DynamicImage::ImageRgba16(picture) => carried(line(picture, row), left, out, clear),
            _ => {}
        }
    }

    /// Row `row` at 16 bits a channel, read by way of `levels`.
    fn deepen(&self, (row, out): (usize, &mut [u16]), levels: &mut [[f32; 4]]) {
        self.read((0, i64::saturating_from(row)), &mut *levels);
        let slots = out.iter_mut().zip(levels.as_flattened());
        slots.for_each(|(slot, level)| *slot = Level::of(*level));
    }
}

/// Where a row's red, green and blue, and what hides its pixels, are put.
pub(super) trait Row: Sized {
    /// How many pixels it has room for.
    fn across(&self) -> usize;
    /// Its first `at` pixels, and the rest.
    fn split(self, at: usize) -> (Self, Self);
    fn put(self, pixels: impl Iterator<Item = [f32; 4]>);
}

impl Row for &mut [[f32; 4]] {
    fn across(&self) -> usize {
        self.len()
    }

    fn split(self, at: usize) -> (Self, Self) {
        self.split_at_mut(at)
    }

    fn put(self, pixels: impl Iterator<Item = [f32; 4]>) {
        self.iter_mut().zip(pixels).for_each(|(slot, pixel)| *slot = pixel);
    }
}

impl Row for Apart<'_> {
    fn across(&self) -> usize {
        self[0].len()
    }

    fn split(self, at: usize) -> (Self, Self) {
        let [red, green, blue, alpha] = self.map(|line| line.split_at_mut(at));
        ([red.0, green.0, blue.0, alpha.0], [red.1, green.1, blue.1, alpha.1])
    }

    fn put(self, pixels: impl Iterator<Item = [f32; 4]>) {
        let [red, green, blue, alpha] = self;
        let slots = red.iter_mut().zip(green).zip(blue).zip(alpha);
        for ((((red, green), blue), alpha), pixel) in slots.zip(pixels) {
            [*red, *green, *blue, *alpha] = pixel;
        }
    }
}

fn opaque<L: Level>(&[red, green, blue]: &[L; 3]) -> [f32; 4] {
    [red.level(), green.level(), blue.level(), 255.0]
}

fn clear<L: Level>(pixel: &[L; 4]) -> [f32; 4] {
    pixel.map(Level::level)
}

/// The picture in one of the four kinds of pixels [`Camera::fill`] reads.
fn readable(picture: Cow<'_, DynamicImage>) -> Cow<'_, DynamicImage> {
    use DynamicImage::{ImageRgb8, ImageRgb16, ImageRgba8, ImageRgba16};
    match *picture {
        ImageRgb8(_) | ImageRgba8(_) | ImageRgb16(_) | ImageRgba16(_) => picture,
        _ if picture.color().bytes_per_pixel() == picture.color().channel_count() => {
            Cow::Owned(ImageRgba8(picture.to_rgba8()))
        }
        _ => Cow::Owned(ImageRgba16(picture.to_rgba16())),
    }
}

/// The picture at 16 bits a channel.
fn deepened(picture: &DynamicImage) -> Deep {
    let camera = Camera(Cow::Borrowed(picture));
    let mut out = Deep::new(picture.width(), picture.height());
    let across = usize::saturating_from(picture.width()).max(1);
    let rows = out.par_chunks_mut(4 * across).enumerate();
    let empty = || vec![[0.0; 4]; across];
    rows.for_each_init(empty, |levels, row| camera.deepen(row, levels));
    out
}

/// Red-eye and patches put right.
fn put_right(mut pixels: Deep, recipe: &Develop) -> Deep {
    for spot in &recipe.red_eye {
        red_eye::fix(&mut pixels, *spot);
    }
    for patch in &recipe.patches {
        mend::mend(&mut pixels, *patch);
    }
    pixels
}

/// A row of a picture, the nearest there is.
fn line<P: Pixel, const N: usize>(
    picture: &ImageBuffer<P, Vec<P::Subpixel>>,
    row: i64,
) -> &[[P::Subpixel; N]] {
    let width = usize::saturating_from(picture.width());
    let last = usize::saturating_from(picture.height()).saturating_sub(1);
    let start = usize::saturating_from(row).min(last) * width;
    picture.as_raw().as_chunks::<N>().0.get(start..start + width).unwrap_or_default()
}

/// A row read from column `left` on, its first and last pixels carried on
/// past its ends.
fn carried<P>(line: &[P], left: i64, out: impl Row, read: impl Fn(&P) -> [f32; 4]) {
    let edge = |pixel: Option<&P>| repeat(pixel.map(&read).unwrap_or_default());
    let inside = line.get(usize::saturating_from(left)..).unwrap_or_default();
    let before = usize::saturating_from(left.saturating_neg()).min(out.across());
    let length = inside.len().min(out.across() - before);
    let (ahead, out) = out.split(before);
    let (out, beyond) = out.split(length);
    ahead.put(edge(line.first()));
    out.put(inside.iter().map(&read));
    beyond.put(edge(line.last()));
}

#[cfg(test)]
mod tests;
