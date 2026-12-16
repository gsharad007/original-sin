//! Collages: chosen photos arranged on one picture, as Picasa made them, and
//! saved as a new JPEG in the library's Collages folder. Originals are only
//! read, and nothing already there is replaced.

mod arrange;
mod pile;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::imageops;
use image::{DynamicImage, Rgba, RgbaImage};
use rayon::prelude::*;
use sin_core::{ContentHash, Dimensions, Facts, MediaKind};
use sin_engine::Cancel;

pub use self::arrange::{Cell, grid, mosaic};
pub use self::pile::{Spot, spots};
use crate::develop::developed;
use crate::files::create_free;
use crate::picture::{decode_at, encode_jpeg, rotated};
use crate::sheet::SheetItem;
use sin_cast::SaturatingFrom;

/// A collage's longest side, in pixels: enough to print at 10 inches.
pub const LONG: u32 = 3000;
/// The folder in the library collages are saved in.
pub const FOLDER: &str = "Collages";

/// How the photos are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Rows of equal spaces, photos cropped to fill them.
    Grid,
    /// Rows of photos at their own shapes, cropped a little to fill.
    Mosaic,
    /// Photos in white borders, tossed onto a pile.
    Pile,
}

impl Style {
    /// Every style, with the name a menu shows.
    pub const ALL: [(&'static str, Self); 3] =
        [("Grid", Self::Grid), ("Mosaic", Self::Mosaic), ("Pile", Self::Pile)];
}

/// The collage's shape, width to height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The shape as a menu shows it, such as `3:2`.
    pub name: &'static str,
    /// Its width, in parts.
    pub width: u32,
    /// Its height, in parts.
    pub height: u32,
}

impl Shape {
    /// Every shape, in the order a menu shows them.
    pub const ALL: [Self; 5] = [
        Self { name: "3:2", width: 3, height: 2 },
        Self { name: "2:3", width: 2, height: 3 },
        Self { name: "4:3", width: 4, height: 3 },
        Self { name: "Square", width: 1, height: 1 },
        Self { name: "16:9", width: 16, height: 9 },
    ];

    /// Its size in pixels, the longest side [`LONG`].
    #[must_use]
    pub fn pixels(self) -> (u32, u32) {
        let (width, height) = (self.width.max(1), self.height.max(1));
        if width >= height { (LONG, LONG * height / width) } else { (LONG * width / height, LONG) }
    }
}

/// How a collage is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollageOptions {
    /// How the photos are laid out.
    pub style: Style,
    /// The collage's shape.
    pub shape: Shape,
    /// A white background; black otherwise.
    pub white: bool,
    /// Space between the photos in a grid or mosaic.
    pub spaced: bool,
}

impl Default for CollageOptions {
    fn default() -> Self {
        Self { style: Style::Mosaic, shape: Shape::ALL[0], white: true, spaced: true }
    }
}

/// Draws the collage: each photo with its edits and turn, in order.
/// Photos that cannot be read are left out.
///
/// # Errors
///
/// Fails when the work is stopped or none of the photos could be read.
pub fn render(
    root: &Path,
    items: &[SheetItem],
    options: CollageOptions,
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<RgbaImage, String> {
    let side = load_side(items.len());
    let done = AtomicUsize::new(0);
    let loaded: Vec<Option<RgbaImage>> = items
        .par_iter()
        .map(|item| {
            if cancel.is_requested() {
                return Err("Stopped making the collage.".to_owned());
            }
            let photo = load(root, item, side);
            report(done.fetch_add(1, Ordering::Relaxed) + 1);
            Ok(photo)
        })
        .collect::<Result<_, _>>()?;
    let photos: Vec<RgbaImage> = loaded.into_iter().flatten().collect();
    if photos.is_empty() {
        return Err("None of the photos could be read.".to_owned());
    }
    Ok(compose(&photos, options))
}

/// How large to draw each photo before it is placed: the fewer photos, the
/// larger each one is in the collage.
fn load_side(count: usize) -> u32 {
    let across = whole(f64::from(u32::try_from(count).unwrap_or(u32::MAX)).sqrt()).max(1);
    (2 * LONG / across).clamp(400, LONG)
}

/// The photo with its edits and turn, about `side` across, if it can be
/// read.
pub(crate) fn load(root: &Path, item: &SheetItem, side: u32) -> Option<RgbaImage> {
    let source = root.join(&item.relative);
    let picture = decode_at(&fs::read(&source).ok()?, &source, side)?;
    let developed = developed(&picture, &item.develop, Some(side));
    Some(rotated(DynamicImage::ImageRgba8(developed), item.rotation).into_rgba8())
}

/// The photos laid out on a canvas of the chosen shape and colour.
pub fn compose(photos: &[RgbaImage], options: CollageOptions) -> RgbaImage {
    let size = options.shape.pixels();
    let colour = if options.white { Rgba([255; 4]) } else { Rgba([0, 0, 0, 255]) };
    let mut canvas = RgbaImage::from_pixel(size.0, size.1, colour);
    let gap = if options.spaced { LONG / 150 } else { 0 };
    let cells = match options.style {
        Style::Grid => grid(photos.len(), size, gap),
        Style::Mosaic => mosaic(&photos.iter().map(shape_of).collect::<Vec<_>>(), size, gap),
        Style::Pile => {
            pile::lay(&mut canvas, photos, &spots(photos.len(), size));
            return canvas;
        }
    };
    for (photo, cell) in photos.iter().zip(cells) {
        let fitted = filled(photo, cell.width, cell.height);
        imageops::overlay(&mut canvas, &fitted, i64::from(cell.x), i64::from(cell.y));
    }
    canvas
}

fn shape_of(photo: &RgbaImage) -> f64 {
    f64::from(photo.width().max(1)) / f64::from(photo.height().max(1))
}

/// The middle of the photo with the space's shape, scaled to fill it.
pub(crate) fn filled(photo: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let (w, h) = (u64::from(photo.width().max(1)), u64::from(photo.height().max(1)));
    let (sw, sh) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let (crop_w, crop_h) = if w * sh > h * sw { (h * sw / sh, h) } else { (w, w * sh / sw) };
    let (crop_w, crop_h) = (narrow(crop_w).max(1), narrow(crop_h).max(1));
    let (x, y) = ((photo.width() - crop_w) / 2, (photo.height() - crop_h) / 2);
    let middle = imageops::crop_imm(photo, x, y, crop_w, crop_h).to_image();
    crate::scale::resized_rgba(&middle, width, height)
}

/// Saves the collage in the library's Collages folder under a new name,
/// and gives back what the library needs to know about the new photo.
///
/// # Errors
///
/// Fails when the folder or the file cannot be written.
pub fn save(root: &Path, collage: &RgbaImage) -> std::io::Result<Facts> {
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let bytes = encode_jpeg(&DynamicImage::ImageRgba8(collage.clone()), 92);
    let target = create_free(&folder, "Collage.jpg", &bytes)?;
    let relative: PathBuf = target.strip_prefix(root).unwrap_or(&target).to_path_buf();
    let content = ContentHash::from_bytes(*blake3::hash(&bytes).as_bytes());
    Ok(Facts {
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        shape: Dimensions::try_new(collage.width(), collage.height()),
        modified: crate::made::now(),
        ..Facts::bare(relative, MediaKind::Photo, content)
    })
}

fn narrow(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// A count of pixels.
fn whole(value: f64) -> u32 {
    u32::saturating_from(value.round().clamp(0.0, f64::from(u32::MAX)))
}

/// A colour channel.
fn byte(value: f64) -> u8 {
    u8::saturating_from(value.round().clamp(0.0, 255.0))
}

/// A position that may lie off the canvas.
fn offset(value: f64) -> i64 {
    i64::saturating_from(value.round().clamp(-1e12, 1e12))
}

#[cfg(test)]
mod tests;
