//! Decoding for the screen: in sRGB and turned the right way up.
//!
//! DNGs are developed from the sensor and other raw files shown through
//! their embedded preview, HEIC and AVIF are decoded in Rust, videos
//! through one frame, and thumbnails are cached by content hash.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{In, Tag};
use image::codecs::jpeg::JpegDecoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use sin_catalog::{Develop, Rotation};
use sin_core::{ContentHash, VisualHash};

use crate::files::replace;
use crate::{colour, heif, scale, video};

pub const THUMB_SIDE: u32 = 256;
const THUMB_QUALITY: u8 = 82;
const MAX_PREVIEW_CANDIDATES: usize = 256;

const RAW: [&str; 9] = ["dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef"];

pub fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RAW.iter().any(|r| r.eq_ignore_ascii_case(e)))
}

/// Decodes a photo and applies its own orientation. A DNG is developed
/// from its sensor data; other raw files show the largest JPEG preview the
/// camera embedded in them.
pub fn decode(bytes: &[u8], path: &Path) -> Option<DynamicImage> {
    if sin_avif::is_avif(bytes) {
        decode_avif(bytes)
    } else if heif::is_heif(bytes) {
        heif::decode(bytes).or_else(|| decode_preview(bytes))
    } else if is_raw(path) {
        sin_raw::develop(bytes, None)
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
            colour::Source::Cicp { primaries, transfer }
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
    let profile = decoder.icc_profile().ok().flatten();
    let image = sin_engine::decoded(decoder)?;
    let mut image = colour::into_srgb(image, colour::source(bytes, profile).as_ref());
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Some(image)
}

/// The JPEG a raw file carries, in sRGB, turned as the raw file says.
fn decode_preview(bytes: &[u8]) -> Option<DynamicImage> {
    let preview = embedded_preview(bytes)?;
    let mut decoder = JpegDecoder::new(Cursor::new(preview)).ok()?;
    let profile = decoder.icc_profile().ok().flatten();
    let image = sin_engine::decoded(decoder)?;
    let mut image = colour::into_srgb(image, colour::source(bytes, profile).as_ref());
    if let Some(orientation) = container_orientation(bytes) {
        image.apply_orientation(orientation);
    }
    Some(image)
}

fn container_orientation(bytes: &[u8]) -> Option<Orientation> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let value = exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0)?;
    Orientation::from_exif(u8::try_from(value).ok()?)
}

/// The largest embedded JPEG in a raw file, by pixel count.
pub fn embedded_preview(bytes: &[u8]) -> Option<&[u8]> {
    let starts =
        bytes.windows(3).enumerate().filter(|(_, w)| *w == [0xFF, 0xD8, 0xFF]).map(|(at, _)| at);
    starts
        .take(MAX_PREVIEW_CANDIDATES)
        .filter_map(|at| {
            let size = imagesize::blob_size(&bytes[at..]).ok()?;
            Some((size.width.saturating_mul(size.height), at))
        })
        .filter(|(pixels, _)| *pixels > 0)
        .max_by_key(|(pixels, at)| (*pixels, std::cmp::Reverse(*at)))
        .map(|(_, at)| &bytes[at..])
}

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

pub fn thumbnail_file(cache: &Path, content: ContentHash) -> PathBuf {
    let hex = content.to_string();
    cache.join(crate::thumbs::FOLDER).join(&hex[..2]).join(format!("{hex}.jpg"))
}

/// A small picture of the photo, from the cache when it was made before.
/// A cached one is marked as used, so trimming keeps it longer.
pub fn thumbnail(
    root: &Path,
    relative: &Path,
    content: ContentHash,
    cache: Option<&Path>,
) -> Option<RgbaImage> {
    let file = cache.map(|cache| thumbnail_file(cache, content));
    let cached = file.as_deref().and_then(|f| fs::read(f).ok());
    if let Some(image) =
        cached.and_then(|found| image::load_from_memory_with_format(&found, ImageFormat::Jpeg).ok())
    {
        file.as_deref().map(crate::thumbs::used);
        return Some(image.to_rgba8());
    }
    let small = small(&root.join(relative))?;
    if let Some(file) = file {
        drop(replace(&file, &encode_jpeg(&small, THUMB_QUALITY)));
    }
    Some(small.to_rgba8())
}

/// Makes the photo's thumbnail and keeps it in the cache, unless it is kept
/// there already. False when the photo cannot be read or the cache written.
pub fn keep_thumbnail(root: &Path, relative: &Path, content: ContentHash, cache: &Path) -> bool {
    let file = thumbnail_file(cache, content);
    if file.exists() {
        return true;
    }
    small(&root.join(relative))
        .is_some_and(|small| replace(&file, &encode_jpeg(&small, THUMB_QUALITY)).is_ok())
}

/// The photo at thumbnail size.
fn small(path: &Path) -> Option<DynamicImage> {
    Some(fitted(picture(path, THUMB_SIDE)?, THUMB_SIDE))
}

/// The photo decoded and scaled down to fit `side`, ready to be developed.
pub fn base(root: &Path, relative: &Path, side: u32) -> Option<DynamicImage> {
    Some(fitted(picture(&root.join(relative), side)?, side))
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
pub fn decode_at(bytes: &[u8], path: &Path, side: u32) -> Option<DynamicImage> {
    if is_raw(path) {
        return raw_at(bytes, side).or_else(|| decode_plain(bytes));
    }
    let plain = !heif::is_heif(bytes) && !sin_avif::is_avif(bytes);
    plain.then(|| scale::jpeg_at(bytes, side)).flatten().or_else(|| decode(bytes, path))
}

/// A raw file at about `side` across. A thumbnail is made from the JPEG
/// the camera embedded, which is quick, when that is big enough; other
/// pictures of a DNG are developed, from 2 by 2 blocks of the sensor where
/// that is enough.
fn raw_at(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    let preview = embedded_preview(bytes).and_then(|jpeg| imagesize::blob_size(jpeg).ok());
    let big_enough = preview.is_some_and(|size| size.width.max(size.height) >= side as usize);
    if side <= THUMB_SIDE && big_enough {
        decode_preview(bytes)
    } else {
        sin_raw::develop(bytes, Some(side)).or_else(|| decode_preview(bytes))
    }
}

/// A small picture of the photo with its edits. A cropped photo is made from
/// the whole file so the crop keeps its detail; others from the thumbnail.
pub fn developed_thumbnail(
    root: &Path,
    relative: &Path,
    content: ContentHash,
    cache: Option<&Path>,
    recipe: &Develop,
) -> Option<RgbaImage> {
    if recipe.is_untouched() {
        return thumbnail(root, relative, content, cache);
    }
    if recipe.crop.is_some() {
        let whole = base(root, relative, THUMB_SIDE * 8)?;
        return Some(crate::develop::developed(&whole, recipe, Some(THUMB_SIDE)));
    }
    let small = DynamicImage::ImageRgba8(thumbnail(root, relative, content, cache)?);
    Some(crate::develop::developed(&small, recipe, None))
}

pub fn encode_jpeg(image: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
    drop(image.to_rgb8().write_with_encoder(encoder));
    bytes
}

pub fn encode_png(image: &DynamicImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    drop(image.write_to(&mut bytes, ImageFormat::Png));
    bytes.into_inner()
}

/// How many pixels sit at each level, per channel and for brightness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Histogram {
    pub red: [u32; 256],
    pub green: [u32; 256],
    pub blue: [u32; 256],
    pub luma: [u32; 256],
}

pub fn histogram(image: &RgbaImage) -> Histogram {
    let mut found = Histogram { red: [0; 256], green: [0; 256], blue: [0; 256], luma: [0; 256] };
    for pixel in image.pixels() {
        let [r, g, b, _] = pixel.0;
        found.red[usize::from(r)] += 1;
        found.green[usize::from(g)] += 1;
        found.blue[usize::from(b)] += 1;
        found.luma[usize::from(luma(r, g, b))] += 1;
    }
    found
}

/// Rec. 601 brightness of a colour.
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    let weighted = u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114;
    u8::try_from(weighted / 1000).unwrap_or(u8::MAX)
}

/// The look-alike hash of a thumbnail, the same measure deep scans use.
pub fn looks_of(thumbnail: &RgbaImage) -> VisualHash {
    sin_engine::visual_hash_of(&DynamicImage::ImageRgba8(thumbnail.clone()))
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let byte = |v: u32| u8::try_from(v % 256).unwrap_or(0);
        let image = RgbImage::from_fn(width, height, |x, y| Rgb([byte(x), byte(y), 90]));
        encode_jpeg(&DynamicImage::ImageRgb8(image), 90)
    }

    #[test]
    fn a_fake_raw_shows_its_largest_preview() {
        let mut raw = b"II*\0 not really a tiff ".to_vec();
        raw.extend(jpeg(16, 12));
        raw.extend(b"\xFF\xD8\xFF garbage that is not a jpeg");
        raw.extend(jpeg(64, 48));
        let image = decode(&raw, Path::new("a.CR2")).expect("preview");
        assert_eq!((image.width(), image.height()), (64, 48));
        assert!(decode(&raw, Path::new("a.jpg")).is_some());
        assert!(is_raw(Path::new("x.nef")) && !is_raw(Path::new("x.jpg")));
        assert!(embedded_preview(b"nothing here").is_none());
    }

    #[test]
    fn a_dng_is_developed_and_its_preview_kept_for_thumbnails() {
        use sin_raw::fixture::{Dng, RGGB};
        let mut dng = Dng::bayer(8, 6, RGGB, &[20_000; 48]).bytes();
        dng.extend(jpeg(64, 48));
        let size = |image: Option<DynamicImage>| image.map(|image| (image.width(), image.height()));
        assert_eq!(size(decode(&dng, Path::new("a.dng"))), Some((8, 6)));
        assert_eq!(size(decode_at(&dng, Path::new("a.DNG"), 1000)), Some((8, 6)));
        assert_eq!(size(decode_at(&dng, Path::new("a.dng"), 64)), Some((64, 48)));
        assert_eq!(
            size(decode_at(&dng, Path::new("a.dng"), THUMB_SIDE)),
            Some((8, 6)),
            "too small a preview"
        );
        let mut other = b"II*\0 not really a tiff ".to_vec();
        other.extend(jpeg(64, 48));
        assert_eq!(size(decode_at(&other, Path::new("a.nef"), 1000)), Some((64, 48)));
        let bare = Dng::bayer(8, 6, RGGB, &[20_000; 48]).bytes();
        assert_eq!(size(decode_at(&bare, Path::new("a.dng"), 64)), Some((8, 6)));
        assert_eq!(size(decode_at(b"nothing", Path::new("a.dng"), 64)), None);
    }

    #[test]
    fn phone_heic_photos_show_upright_and_videos_never_load_whole() {
        let root = tempfile::tempdir().expect("temp");
        let heic = include_bytes!("../tests/fixtures/turned.heic");
        fs::write(root.path().join("a.HEIC"), heic).expect("write");
        let shown = base(root.path(), Path::new("a.HEIC"), 48).expect("decoded");
        assert_eq!((shown.width(), shown.height()), (32, 48), "upright, then fitted");
        fs::write(root.path().join("clip.mp4"), b"not a video").expect("write");
        assert!(base(root.path(), Path::new("clip.mp4"), 48).is_none());
    }

    /// The pixel at `x`, `y`, and whether it is within `within` levels of
    /// `wanted`.
    fn near(image: &DynamicImage, (x, y): (u32, u32), wanted: [u8; 3], within: u8) -> bool {
        let found = image.to_rgb8().get_pixel(x, y).0;
        found.iter().zip(wanted).all(|(&found, wanted)| found.abs_diff(wanted) <= within)
    }

    #[test]
    fn avif_photos_show_upright_in_srgb_whole_or_scaled() {
        let deep = include_bytes!("../../sin-avif/tests/fixtures/deep.avif");
        let shown = decode(deep, Path::new("deep.avif")).expect("decoded");
        // The Display P3 colours turned by LittleCMS instead.
        assert!(near(&shown, (32, 24), [136, 132, 119], 4));
        assert!(near(&shown, (6, 6), [255, 0, 0], 4), "P3 red is past sRGB's");
        assert!(near(&shown, (60, 44), [20, 49, 227], 4));
        let turned = include_bytes!("../../sin-avif/tests/fixtures/turned.avif");
        let small = decode_at(turned, Path::new("turned.AVIF"), 16).expect("decoded");
        assert_eq!((small.width(), small.height()), (48, 64), "whole and upright");
        assert!(decode(&turned[..200], Path::new("cut.avif")).is_none());
    }

    #[test]
    fn rotation_turns_clockwise_in_quarters() {
        let image = DynamicImage::ImageRgb8(RgbImage::new(4, 2));
        assert_eq!(rotated(image.clone(), Rotation::quarter_turns(1)).width(), 2);
        assert_eq!(rotated(image.clone(), Rotation::quarter_turns(2)).width(), 4);
        assert_eq!(rotated(image.clone(), Rotation::quarter_turns(3)).height(), 4);
        assert_eq!(rotated(image, Rotation::default()).width(), 4);
    }

    #[test]
    fn fitting_shrinks_but_never_enlarges() {
        let big = DynamicImage::ImageRgb8(RgbImage::new(400, 200));
        assert_eq!(fitted(big, 100).width(), 100);
        let small = DynamicImage::ImageRgb8(RgbImage::new(40, 20));
        assert_eq!(fitted(small, 100).width(), 40);
    }

    #[test]
    fn thumbnails_are_cached_by_content() {
        let (root, cache) =
            (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
        fs::write(root.path().join("a.jpg"), jpeg(600, 300)).expect("write");
        let content = ContentHash::from_bytes([7; 32]);
        let thumb =
            thumbnail(root.path(), Path::new("a.jpg"), content, Some(cache.path())).expect("thumb");
        assert_eq!(thumb.width(), THUMB_SIDE);
        fs::remove_file(root.path().join("a.jpg")).expect("remove");
        let again = thumbnail(root.path(), Path::new("a.jpg"), content, Some(cache.path()))
            .expect("cached");
        assert_eq!(again.dimensions(), thumb.dimensions());
        assert!(thumbnail(root.path(), Path::new("a.jpg"), content, None).is_none());
    }

    #[test]
    fn thumbnails_are_kept_ahead_only_when_missing() {
        let (root, cache) =
            (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
        fs::write(root.path().join("a.jpg"), jpeg(600, 300)).expect("write");
        let content = ContentHash::from_bytes([8; 32]);
        assert!(keep_thumbnail(root.path(), Path::new("a.jpg"), content, cache.path()));
        assert!(thumbnail_file(cache.path(), content).exists());
        fs::remove_file(root.path().join("a.jpg")).expect("remove");
        assert!(keep_thumbnail(root.path(), Path::new("a.jpg"), content, cache.path()));
        let other = ContentHash::from_bytes([9; 32]);
        assert!(!keep_thumbnail(root.path(), Path::new("a.jpg"), other, cache.path()));
    }

    #[test]
    fn the_base_is_fitted_and_bad_files_give_none() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), jpeg(300, 100)).expect("write");
        let shown = base(root.path(), Path::new("a.jpg"), 150).expect("shown");
        assert_eq!((shown.width(), shown.height()), (150, 50));
        assert!(base(root.path(), Path::new("gone.jpg"), 150).is_none());
        fs::write(root.path().join("bad.jpg"), b"not a picture").expect("write");
        assert!(base(root.path(), Path::new("bad.jpg"), 150).is_none());
    }

    #[test]
    fn thumbnails_show_the_edits() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), jpeg(1200, 600)).expect("write");
        let content = ContentHash::from_bytes([8; 32]);
        let make = |recipe: &Develop| {
            developed_thumbnail(root.path(), Path::new("a.jpg"), content, None, recipe)
        };
        let plain = make(&Develop::default()).expect("plain");
        let crop = sin_catalog::develop::Crop::new(0.0, 0.0, 0.25, 0.5);
        let cropped = make(&Develop { crop, ..Develop::default() }).expect("cropped");
        assert_eq!(cropped.dimensions(), (THUMB_SIDE, THUMB_SIDE), "made from the whole file");
        let grey =
            Develop { finish: sin_catalog::develop::Finish::BlackWhite, ..Develop::default() };
        let mono = make(&grey).expect("mono");
        assert_eq!(mono.dimensions(), plain.dimensions());
        assert!(mono.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
    }

    #[test]
    fn png_encoding_round_trips_and_looks_are_stable() {
        let shade = |x: u32| u8::try_from(x * 8).unwrap_or(255);
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 32, |x, _| Rgb([shade(x); 3])));
        let back = image::load_from_memory(&encode_png(&image)).expect("png");
        assert_eq!(back.to_rgb8(), image.to_rgb8());
        assert_eq!(looks_of(&image.to_rgba8()), looks_of(&back.to_rgba8()));
    }

    #[test]
    fn histograms_count_every_pixel_per_level() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, image::Rgba([255, 255, 255, 255]));
        let found = histogram(&image);
        assert_eq!((found.red[255], found.green[0], found.green[255]), (2, 1, 1));
        assert_eq!((found.luma[76], found.luma[255]), (1, 1));
        assert_eq!(found.blue.iter().sum::<u32>(), 2);
    }
}
