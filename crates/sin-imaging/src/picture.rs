//! Decoding for the screen: in sRGB and turned the right way up.
//!
//! Raw files are developed from the sensor where `sin-raw` reads them and
//! shown through their embedded preview where it does not, HEIC and AVIF are decoded in Rust, videos
//! through one frame, and thumbnails are cached by content hash.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{In, Tag};
use image::codecs::jpeg::JpegDecoder;
use image::metadata::Orientation;
use image::{
    DynamicImage, GenericImageView as _, ImageDecoder, ImageFormat, ImageReader, RgbaImage,
};
use imagesize::{ImageSize, blob_size};
use memchr::memmem;
use rayon::prelude::*;
use sin_catalog::{Develop, Rotation};
use sin_core::{ContentHash, MediaKind, VisualHash};

use crate::files::replace_cached;
use crate::{colour, heif, scale, video};
use sin_cast::SaturatingFrom;

/// The longest side of a thumbnail, in pixels.
pub const THUMB_SIDE: u32 = 256;
/// The longest side of a large thumbnail, for big tiles and dense screens.
pub const LARGE_THUMB_SIDE: u32 = 2 * THUMB_SIDE;
const THUMB_QUALITY: u8 = 82;
const MAX_PREVIEWS: usize = 256;
/// How big a copy of a camera's own JPEG a raw file's colours are fitted
/// to, across.
const LOOK_SIDE: u32 = 768;
/// How many pixels are counted at a time on each core.
const COUNTED: usize = 1 << 16;

/// Decodes a photo and applies its own orientation. A raw file is
/// developed from its sensor data where that is read, else shows the
/// largest JPEG preview the camera embedded in it.
#[must_use]
pub fn decode(bytes: &[u8], path: &Path) -> Option<DynamicImage> {
    if sin_avif::is_avif(bytes) {
        decode_avif(bytes)
    } else if heif::is_heif(bytes) {
        heif::decode(bytes).or_else(|| decode_preview(bytes))
    } else if MediaKind::is_raw(path) {
        sin_raw::develop(bytes, None, || camera_look(bytes))
            .or_else(|| decode_preview(bytes))
            .or_else(|| decode_plain(bytes))
    } else {
        decode_plain(bytes).or_else(|| decode_preview(bytes))
    }
}

/// An AVIF photo, in sRGB, turned upright.
fn decode_avif(bytes: &[u8]) -> Option<DynamicImage> {
    let avif = sin_avif::decode(bytes)?;
    let source = avif.colours.map(|colours| match colours {
        sin_avif::Colours::Profile(profile) => colour::Source::Profile(profile),
        sin_avif::Colours::Cicp { primaries, transfer } => {
            colour::Source::Cicp { primaries, transfer, brightest: avif.brightest }
        }
    });
    Some(colour::into_srgb(avif.picture, source.as_ref()))
}

/// A photo the `image` crate reads, in sRGB, turned upright.
fn decode_plain(bytes: &[u8]) -> Option<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.format()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    upright(decoder, bytes, orientation)
}

/// As [`decode_preview`], at no less than `side` across, where it is much
/// bigger.
fn preview_at(bytes: &[u8], jpeg: &[u8], side: u32) -> Option<DynamicImage> {
    let whole = blob_size(jpeg).ok()?;
    let is_worth_it = whole.width.max(whole.height) >= 2 * usize::saturating_from(side);
    let (image, profile) = is_worth_it.then(|| scale::jpeg_unturned(jpeg, side)).flatten()?;
    let mut image = colour::into_srgb(image, colour::source(bytes, profile).as_ref());
    image.apply_orientation(container_orientation(bytes).unwrap_or(Orientation::NoTransforms));
    Some(image)
}

/// The JPEG a raw file carries, in sRGB, turned as the raw file says.
fn decode_preview(bytes: &[u8]) -> Option<DynamicImage> {
    let preview = embedded_preview(bytes)?;
    let decoder = JpegDecoder::new(Cursor::new(preview)).ok()?;
    upright(decoder, bytes, container_orientation(bytes))
}

/// What a decoder reads, in sRGB by its profile or the file's, turned as
/// asked.
fn upright(
    mut decoder: impl ImageDecoder,
    bytes: &[u8],
    orientation: Option<Orientation>,
) -> Option<DynamicImage> {
    let profile = decoder.icc_profile().ok().flatten();
    let image = sin_engine::decoded(decoder)?;
    let mut image = colour::into_srgb(image, colour::source(bytes, profile).as_ref());
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Some(image)
}

/// The camera's own JPEG inside a raw file, a few hundred pixels across,
/// in sRGB and as it lies on the sensor: what the colours of a raw file
/// with no colour matrix are fitted to.
fn camera_look(bytes: &[u8]) -> Option<sin_raw::Look> {
    let jpeg = embedded_preview(bytes)?;
    let size = blob_size(jpeg).ok()?;
    let size = (u32::try_from(size.width).ok()?, u32::try_from(size.height).ok()?);
    let (image, profile) = scale::jpeg_unturned(jpeg, LOOK_SIDE)?;
    let picture = colour::into_srgb(image, colour::source(bytes, profile).as_ref()).to_rgb8();
    Some(sin_raw::Look { picture, size })
}

fn container_orientation(bytes: &[u8]) -> Option<Orientation> {
    let exif = sin_engine::exif_in(bytes)?;
    let value = exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0)?;
    Orientation::from_exif(u8::try_from(value).ok()?)
}

/// The largest embedded JPEG in a raw file, by pixel count. Lossless
/// JPEG, in which some cameras keep the sensor data, is no picture, and
/// nor are bytes of it that only start like a JPEG.
#[must_use]
pub fn embedded_preview(bytes: &[u8]) -> Option<&[u8]> {
    // WHY: a file is looked through for two bytes far sooner than for three that may overlap
    let starts = memmem::find_iter(bytes, &[0xD8, 0xFF]).filter_map(|at| at.checked_sub(1));
    starts
        .filter(|&at| bytes.get(at) == Some(&0xFF))
        .filter_map(|at| Some((shown_pixels(bytes.get(at..)?)?, at)))
        .take(MAX_PREVIEWS)
        .max_by_key(|(pixels, at)| (*pixels, std::cmp::Reverse(*at)))
        .and_then(|(_, at)| bytes.get(at..))
}

/// How many pixels a JPEG shows, by its frame, found by stepping over the
/// segments before it; none for one no viewer shows, or for bytes that are
/// no JPEG.
fn shown_pixels(jpeg: &[u8]) -> Option<u64> {
    let mut at = 2;
    while let Some(&[0xFF, marker, high, low]) = jpeg.get(at..at + 4) {
        let length = usize::from(u16::from_be_bytes([high, low]));
        match marker {
            0xC0..=0xC2 => return frame_pixels(jpeg.get(at + 4..at + 2 + length)?),
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDA => return None,
            _ => at += 2 + length,
        }
    }
    None
}

/// The pixels of a frame header: eight bits, a size, and three bytes for
/// each of one, three or four components.
fn frame_pixels(frame: &[u8]) -> Option<u64> {
    let &[8, h1, h0, w1, w0, count @ (1 | 3 | 4), ref components @ ..] = frame else { return None };
    let size = |high, low| u64::from(u16::from_be_bytes([high, low]));
    let pixels = size(h1, h0) * size(w1, w0);
    (pixels > 0 && components.len() == usize::from(count) * 3).then_some(pixels)
}

/// The picture turned as `rotation` says.
#[must_use]
pub fn rotated(image: DynamicImage, rotation: Rotation) -> DynamicImage {
    match rotation.turns() {
        1 => image.rotate90(),
        2 => image.rotate180(),
        3 => image.rotate270(),
        _ => image,
    }
}

/// Scaled down to fit in a square of `side`, never up.
#[must_use]
pub fn fitted(image: DynamicImage, side: u32) -> DynamicImage {
    scale::fitted(&image, side).unwrap_or(image)
}

/// Where the thumbnail of the photo with this content is kept in `cache`.
#[must_use]
pub fn thumbnail_file(cache: &Path, content: ContentHash) -> PathBuf {
    kept_file(cache, content, THUMB_SIDE)
}

/// Where the thumbnail of this size is kept: a large one beside the small.
fn kept_file(cache: &Path, content: ContentHash, side: u32) -> PathBuf {
    let hex = content.to_string();
    let shelf = hex.get(..2).unwrap_or_default();
    let mark = if side > THUMB_SIDE { "-large" } else { "" };
    cache.join(crate::thumbs::FOLDER).join(shelf).join(format!("{hex}{mark}.jpg"))
}

/// A small picture of the photo, from the cache when it was made before.
/// A cached one is marked as used, so trimming keeps it longer.
#[must_use]
pub fn thumbnail(
    root: &Path,
    relative: &Path,
    content: ContentHash,
    cache: Option<&Path>,
) -> Option<RgbaImage> {
    thumbnail_at((root, relative), (content, cache), THUMB_SIDE)
}

/// As [`thumbnail`], of either size.
fn thumbnail_at(
    (root, relative): (&Path, &Path),
    (content, cache): (ContentHash, Option<&Path>),
    side: u32,
) -> Option<RgbaImage> {
    let file = cache.map(|cache| kept_file(cache, content, side));
    let cached = file.as_deref().and_then(|f| fs::read(f).ok());
    if let Some(image) =
        cached.and_then(|found| image::load_from_memory_with_format(&found, ImageFormat::Jpeg).ok())
    {
        file.as_deref().map(crate::thumbs::used);
        return Some(image.to_rgba8());
    }
    let small = small(&root.join(relative), side)?;
    if let Some(file) = file {
        drop(replace_cached(&file, &encode_jpeg(&small, THUMB_QUALITY)));
    }
    Some(small.to_rgba8())
}

/// Makes the photo's thumbnail and keeps it in the cache, unless it is kept
/// there already. False when the photo cannot be read or the cache written.
#[must_use]
pub fn keep_thumbnail(
    (root, relative): (&Path, &Path),
    content: ContentHash,
    cache: &Path,
) -> bool {
    let file = thumbnail_file(cache, content);
    if file.exists() {
        return true;
    }
    small(&root.join(relative), THUMB_SIDE)
        .is_some_and(|small| replace_cached(&file, &encode_jpeg(&small, THUMB_QUALITY)).is_ok())
}

/// The photo no more than `side` across.
fn small(path: &Path, side: u32) -> Option<DynamicImage> {
    Some(fitted(picture(path, side)?, side))
}

/// The photo decoded and scaled down to fit `side`, ready to be developed.
#[must_use]
pub fn base(root: &Path, relative: &Path, side: u32) -> Option<DynamicImage> {
    Some(fitted(picture(&root.join(relative), side)?, side))
}

/// The photo decoded at no less than `side` across, or whole where it is not
/// that big. For one in an added folder that is not there now, the largest
/// picture of it kept in `cache`.
#[must_use]
pub fn base_or_kept(
    (root, relative): (&Path, &Path),
    (content, cache): (ContentHash, Option<&Path>),
    side: u32,
) -> Option<DynamicImage> {
    if relative.is_absolute() && !relative.exists() {
        return crate::previews::kept(cache?, content);
    }
    picture(&root.join(relative), side)
}

/// A photo decoded whole, or a frame of a video at about `side`. Videos are
/// never read into memory: ffmpeg reads the part it needs.
fn picture(path: &Path, side: u32) -> Option<DynamicImage> {
    if video::is_video(path) {
        video::frame(path, side)
    } else {
        decode_at(&fs::read(path).ok()?, path, side)
    }
}

/// Decodes a photo at no less than `side` across where it is much bigger,
/// which for a JPEG skips most of the work, else whole.
#[must_use]
pub fn decode_at(bytes: &[u8], path: &Path, side: u32) -> Option<DynamicImage> {
    if MediaKind::is_raw(path) {
        return raw_at(bytes, side).or_else(|| decode_plain(bytes));
    }
    let is_coded_whole = heif::is_heif(bytes) || sin_avif::is_avif(bytes);
    let smaller = if is_coded_whole { heif_at(bytes, side) } else { scale::jpeg_at(bytes, side) };
    smaller.or_else(|| decode(bytes, path))
}

/// The small picture a HEIC file keeps of its photo, which is a thumbnail of
/// it where that is big enough; none for other pictures of it.
fn heif_at(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    let is_thumbnail = side <= LARGE_THUMB_SIDE && !sin_avif::is_avif(bytes);
    is_thumbnail.then(|| heif::small(bytes, side)).flatten()
}

/// A raw file at about `side` across. A thumbnail is made from the JPEG
/// the camera embedded, which is quick, when that is big enough; other
/// pictures are developed, from 2 by 2 blocks of the sensor where that is
/// enough.
fn raw_at(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    let is_big_enough =
        |size: ImageSize| size.width.max(size.height) >= usize::saturating_from(side);
    let preview = (side <= LARGE_THUMB_SIDE).then(|| embedded_preview(bytes)).flatten();
    let preview = preview.filter(|jpeg| blob_size(jpeg).is_ok_and(is_big_enough));
    if let Some(jpeg) = preview {
        return preview_at(bytes, jpeg, side).or_else(|| decode_preview(bytes));
    }
    sin_raw::develop(bytes, Some(side), || camera_look(bytes)).or_else(|| decode_preview(bytes))
}

/// A small picture of the photo with its edits.
#[must_use]
pub fn developed_thumbnail(
    root: &Path,
    relative: &Path,
    content: ContentHash,
    cache: Option<&Path>,
    recipe: &Develop,
) -> Option<RgbaImage> {
    developed_thumbnail_at((root, relative), (content, cache), (recipe, THUMB_SIDE))
}

/// As [`developed_thumbnail`], at most `side` across: [`THUMB_SIDE`] or
/// [`LARGE_THUMB_SIDE`]. A cropped photo is made from the whole file so the
/// crop keeps its detail; others from the thumbnail.
#[must_use]
pub fn developed_thumbnail_at(
    photo: (&Path, &Path),
    kept: (ContentHash, Option<&Path>),
    (recipe, side): (&Develop, u32),
) -> Option<RgbaImage> {
    if recipe.is_untouched() {
        return thumbnail_at(photo, kept, side);
    }
    if recipe.crop.is_some() {
        let whole = base_or_kept(photo, kept, side * 8)?;
        return Some(crate::develop::developed(&whole, recipe, Some(side)));
    }
    let small = DynamicImage::ImageRgba8(thumbnail_at(photo, kept, side)?);
    Some(crate::develop::developed(&small, recipe, None))
}

/// The picture as a JPEG of this quality, from 1 to 100; empty if it cannot
/// be encoded.
#[must_use]
pub fn encode_jpeg(image: &DynamicImage, quality: u8) -> Vec<u8> {
    crate::jpeg::encoded(image, quality)
}

/// The picture as a PNG; empty if it cannot be encoded.
#[must_use]
pub fn encode_png(image: &DynamicImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    drop(image.write_to(&mut bytes, ImageFormat::Png));
    bytes.into_inner()
}

/// How many pixels sit at each level, per channel and for brightness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Histogram {
    /// Pixels at each level of red.
    pub red: [u32; 256],
    /// Pixels at each level of green.
    pub green: [u32; 256],
    /// Pixels at each level of blue.
    pub blue: [u32; 256],
    /// Pixels at each level of brightness.
    pub luma: [u32; 256],
}

impl Histogram {
    const EMPTY: Self = Self { red: [0; 256], green: [0; 256], blue: [0; 256], luma: [0; 256] };

    fn of(pixels: &[[u8; 4]]) -> Self {
        let mut found = Self::EMPTY;
        for pixel in pixels {
            found.count(*pixel);
        }
        found
    }

    /// One more pixel.
    fn count(&mut self, [r, g, b, _]: [u8; 4]) {
        let Self { red, green, blue, luma: light } = self;
        for (levels, level) in [(red, r), (green, g), (blue, b), (light, luma(r, g, b))] {
            levels.get_mut(usize::from(level)).into_iter().for_each(|count| *count += 1);
        }
    }

    /// The pixels of both.
    fn with(mut self, other: &Self) -> Self {
        let Self { red, green, blue, luma } = &mut self;
        let all = [(red, &other.red), (green, &other.green), (blue, &other.blue)];
        for (levels, more) in all.into_iter().chain([(luma, &other.luma)]) {
            levels.iter_mut().zip(more).for_each(|(count, more)| *count += more);
        }
        self
    }
}

/// How many of the picture's pixels sit at each level.
#[must_use]
pub fn histogram(image: &RgbaImage) -> Histogram {
    let bands = image.as_raw().as_chunks::<4>().0.par_chunks(COUNTED);
    bands.map(Histogram::of).reduce(|| Histogram::EMPTY, |one, other| one.with(&other))
}

/// The average colour of the square `reach` pixels either side of a point
/// given as fractions of the picture, on the scale of 0 to 255.
#[must_use]
pub fn colour_at(image: &DynamicImage, (x, y): (f64, f64), reach: u32) -> Option<[f64; 3]> {
    let (width, height) = image.dimensions();
    let inside = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && width * height > 0;
    let at =
        |fraction: f64, size: u32| u32::saturating_from(fraction * f64::from(size)).min(size - 1);
    let (column, row) = inside.then(|| (at(x, width), at(y, height)))?;
    let span = |middle: u32, size: u32| {
        let first = middle.saturating_sub(reach);
        (first, (middle + reach).min(size - 1) + 1 - first)
    };
    let ((left, across), (top, down)) = (span(column, width), span(row, height));
    let square = image.crop_imm(left, top, across, down).into_rgb16();
    let mean = |channel: usize| {
        let levels = square.pixels().filter_map(|pixel| pixel.0.get(channel));
        levels.map(|level| f64::from(*level)).sum::<f64>() / 257.0 / f64::from(across * down)
    };
    Some([mean(0), mean(1), mean(2)])
}

/// Rec. 601 brightness of a colour.
#[must_use]
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    let weighted = u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114;
    u8::try_from(weighted / 1000).unwrap_or(u8::MAX)
}

/// The look-alike hash of a thumbnail, the same measure deep scans use.
#[must_use]
pub fn looks_of(thumbnail: &RgbaImage) -> VisualHash {
    sin_engine::visual_hash_of(&DynamicImage::ImageRgba8(thumbnail.clone()))
}

#[cfg(test)]
mod tests;
