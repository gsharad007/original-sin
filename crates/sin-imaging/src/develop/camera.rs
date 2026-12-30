//! The camera picture, read a row at a time whatever its depth.

use std::borrow::Cow;

use image::{DynamicImage, ImageBuffer, Pixel};
use rayon::prelude::*;
use sin_cast::SaturatingFrom;
use sin_catalog::develop::Develop;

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
    pub(super) fn read(&self, (left, row): (i64, i64), out: &mut [[f32; 4]]) {
        match self.picture() {
            DynamicImage::ImageRgb8(picture) => carried(line(picture, row), left, out, opaque),
            DynamicImage::ImageRgba8(picture) => carried(line(picture, row), left, out, clear),
            DynamicImage::ImageRgb16(picture) => carried(line(picture, row), left, out, opaque),
            DynamicImage::ImageRgba16(picture) => carried(line(picture, row), left, out, clear),
            _ => {}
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
    rows.for_each_init(
        || vec![[0.0; 4]; across],
        |levels, (row, out)| {
            camera.read((0, i64::saturating_from(row)), levels);
            out.iter_mut()
                .zip(levels.as_flattened())
                .for_each(|(slot, level)| *slot = Level::of(*level));
        },
    );
    out
}

/// Red-eye and patches put right.
fn put_right(mut pixels: Deep, recipe: &Develop) -> Deep {
    let has_any = pixels.width() > 0 && pixels.height() > 0;
    for spot in recipe.red_eye.iter().filter(|_| has_any) {
        red_eye::fix(&mut pixels, *spot);
    }
    for patch in recipe.patches.iter().filter(|_| has_any) {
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
fn carried<P>(line: &[P], left: i64, out: &mut [[f32; 4]], read: impl Fn(&P) -> [f32; 4]) {
    let before = usize::saturating_from(left.saturating_neg()).min(out.len());
    let inside = line.get(usize::saturating_from(left)..).unwrap_or_default();
    let (ahead, out) = out.split_at_mut(before);
    let (out, beyond) = out.split_at_mut(inside.len().min(out.len()));
    ahead.fill(line.first().map(&read).unwrap_or_default());
    out.iter_mut().zip(inside).for_each(|(slot, pixel)| *slot = read(pixel));
    beyond.fill(line.last().map(&read).unwrap_or_default());
}

#[cfg(test)]
mod tests;
