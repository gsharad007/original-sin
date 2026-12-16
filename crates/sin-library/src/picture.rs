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
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use sin_catalog::{Develop, Rotation};
use sin_core::{ContentHash, VisualHash};

use crate::files::replace;
use crate::{colour, heif, scale, video};
use sin_cast::SaturatingFrom;

/// The longest side of a thumbnail, in pixels.
pub const THUMB_SIDE: u32 = 256;
const THUMB_QUALITY: u8 = 82;
const MAX_PREVIEW_CANDIDATES: usize = 256;
/// How big a copy of a camera's own JPEG a raw file's colours are fitted
/// to, across.
const LOOK_SIDE: u32 = 768;

const RAW: [&str; 9] = ["dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef"];

/// Whether the file is a camera's raw file, by its extension.
#[must_use]
pub fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RAW.iter().any(|r| r.eq_ignore_ascii_case(e)))
}

/// Decodes a photo and applies its own orientation. A raw file is
/// developed from its sensor data where that is read, else shows the
/// largest JPEG preview the camera embedded in it.
#[must_use]
pub fn decode(bytes: &[u8], path: &Path) -> Option<DynamicImage> {
    if sin_avif::is_avif(bytes) {
        decode_avif(bytes)
    } else if heif::is_heif(bytes) {
        heif::decode(bytes).or_else(|| decode_preview(bytes))
    } else if is_raw(path) {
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

/// The camera's own JPEG inside a raw file, a few hundred pixels across,
/// in sRGB and as it lies on the sensor: what the colours of a raw file
/// with no colour matrix are fitted to.
fn camera_look(bytes: &[u8]) -> Option<sin_raw::Look> {
    let jpeg = embedded_preview(bytes)?;
    let size = imagesize::blob_size(jpeg).ok()?;
    let size = (u32::try_from(size.width).ok()?, u32::try_from(size.height).ok()?);
    let (image, profile) = scale::jpeg_unturned(jpeg, LOOK_SIDE)?;
    let picture = colour::into_srgb(image, colour::source(bytes, profile).as_ref()).to_rgb8();
    Some(sin_raw::Look { picture, size })
}

fn container_orientation(bytes: &[u8]) -> Option<Orientation> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let value = exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0)?;
    Orientation::from_exif(u8::try_from(value).ok()?)
}

/// The largest embedded JPEG in a raw file, by pixel count. Lossless
/// JPEG, in which some cameras keep the sensor data, is no picture.
#[must_use]
pub fn embedded_preview(bytes: &[u8]) -> Option<&[u8]> {
    let starts =
        bytes.windows(3).enumerate().filter(|(_, w)| *w == [0xFF, 0xD8, 0xFF]).map(|(at, _)| at);
    starts
        .take(MAX_PREVIEW_CANDIDATES)
        .filter(|&at| bytes.get(at..).is_some_and(|rest| !lossless(rest)))
        .filter_map(|at| {
            let size = imagesize::blob_size(bytes.get(at..)?).ok()?;
            Some((size.width.saturating_mul(size.height), at))
        })
        .filter(|(pixels, _)| *pixels > 0)
        .max_by_key(|(pixels, at)| (*pixels, std::cmp::Reverse(*at)))
        .and_then(|(_, at)| bytes.get(at..))
}

/// Whether a JPEG's frame is lossless (process 14 or its kin), found by
/// stepping over the segments before it.
fn lossless(jpeg: &[u8]) -> bool {
    let mut at = 2;
    while let Some(&[0xFF, marker, high, low]) = jpeg.get(at..at + 4) {
        match marker {
            0xC3 | 0xC7 | 0xCB | 0xCF => return true,
            0xC0..=0xC2 | 0xC5 | 0xC6 | 0xC9 | 0xCA | 0xCD | 0xCE | 0xDA => return false,
            _ => at += 2 + usize::from(u16::from_be_bytes([high, low])),
        }
    }
    false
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
    let hex = content.to_string();
    let shelf = hex.get(..2).unwrap_or_default();
    cache.join(crate::thumbs::FOLDER).join(shelf).join(format!("{hex}.jpg"))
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
#[must_use]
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
#[must_use]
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
#[must_use]
pub fn decode_at(bytes: &[u8], path: &Path, side: u32) -> Option<DynamicImage> {
    if is_raw(path) {
        return raw_at(bytes, side).or_else(|| decode_plain(bytes));
    }
    let plain = !heif::is_heif(bytes) && !sin_avif::is_avif(bytes);
    plain.then(|| scale::jpeg_at(bytes, side)).flatten().or_else(|| decode(bytes, path))
}

/// A raw file at about `side` across. A thumbnail is made from the JPEG
/// the camera embedded, which is quick, when that is big enough; other
/// pictures are developed, from 2 by 2 blocks of the sensor where that is
/// enough.
fn raw_at(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    let preview = embedded_preview(bytes).and_then(|jpeg| imagesize::blob_size(jpeg).ok());
    let big_enough =
        preview.is_some_and(|size| size.width.max(size.height) >= usize::saturating_from(side));
    if side <= THUMB_SIDE && big_enough {
        decode_preview(bytes)
    } else {
        sin_raw::develop(bytes, Some(side), || camera_look(bytes)).or_else(|| decode_preview(bytes))
    }
}

/// A small picture of the photo with its edits. A cropped photo is made from
/// the whole file so the crop keeps its detail; others from the thumbnail.
#[must_use]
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

/// The picture as a JPEG of this quality, from 1 to 100; empty if it cannot
/// be encoded.
#[must_use]
pub fn encode_jpeg(image: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
    drop(image.to_rgb8().write_with_encoder(encoder));
    bytes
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

/// One more pixel at `level`.
fn counted(levels: &mut [u32; 256], level: u8) {
    if let Some(count) = levels.get_mut(usize::from(level)) {
        *count += 1;
    }
}

/// How many of the picture's pixels sit at each level.
#[must_use]
pub fn histogram(image: &RgbaImage) -> Histogram {
    let mut found = Histogram { red: [0; 256], green: [0; 256], blue: [0; 256], luma: [0; 256] };
    for pixel in image.pixels() {
        let [r, g, b, _] = pixel.0;
        counted(&mut found.red, r);
        counted(&mut found.green, g);
        counted(&mut found.blue, b);
        counted(&mut found.luma, luma(r, g, b));
    }
    found
}

/// The average colour of the square `reach` pixels either side of a point
/// given as fractions of the picture, on the scale of 0 to 255.
#[must_use]
pub fn colour_at(image: &DynamicImage, (x, y): (f64, f64), reach: u32) -> Option<[f64; 3]> {
    let pixels = image.to_rgba16();
    let (width, height) = pixels.dimensions();
    let inside = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && width * height > 0;
    let at =
        |fraction: f64, size: u32| u32::saturating_from(fraction * f64::from(size)).min(size - 1);
    let (column, row) = inside.then(|| (at(x, width), at(y, height)))?;
    let span =
        |middle: u32, size: u32| middle.saturating_sub(reach)..=(middle + reach).min(size - 1);
    let mut sum = [0.0; 3];
    let mut count = 0.0;
    for row in span(row, height) {
        for column in span(column, width) {
            let pixel = pixels.get_pixel(column, row).0;
            for (total, value) in sum.iter_mut().zip(pixel) {
                *total += f64::from(value) / 257.0;
            }
            count += 1.0;
        }
    }
    Some(sum.map(|total| total / count))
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

    /// A scene of a grey ramp above blocks of colour, in linear sRGB.
    fn scene(x: u32, y: u32) -> [f64; 3] {
        const BLOCKS: [[f64; 3]; 4] =
            [[0.60, 0.08, 0.05], [0.08, 0.45, 0.06], [0.05, 0.10, 0.55], [0.55, 0.50, 0.06]];
        if y < 24 {
            return [0.02 + 0.7 * f64::from(x) / 127.0; 3];
        }
        BLOCKS[usize::saturating_from(x / 32)]
            .map(|v| v * [1.0, 0.5, 0.25][usize::saturating_from(((y - 24) / 24).min(2))])
    }

    fn srgb(v: f64) -> u8 {
        let encoded =
            if v <= 0.003_130_8 { v * 12.92 } else { 1.055f64.mul_add(v.powf(1.0 / 2.4), -0.055) };
        u8::saturating_from((encoded * 255.0).round().clamp(0.0, 255.0))
    }

    /// The sensor's readings of the scene under light far from white, above
    /// a black of 512, as little-endian words.
    fn sony_readings() -> Vec<u8> {
        let light = [0.5, 1.0, 0.7];
        (0..128 * 96_u32)
            .flat_map(|at| {
                let (x, y) = (at % 128, at / 128);
                let colour =
                    [[0, 1], [1, 2]][usize::saturating_from(y % 2)][usize::saturating_from(x % 2)];
                let reading = (scene(x, y)[colour] * light[colour]).mul_add(15_000.0, 512.0);
                u16::saturating_from(reading.round()).to_le_bytes()
            })
            .collect()
    }

    /// A Sony raw file of the scene, 128 by 96, its readings stored as they
    /// are under light far from white, with the camera's own JPEG of it at
    /// half the size.
    fn sony_raw() -> Vec<u8> {
        use sin_raw::fixture::{CameraFile, Value};
        let look = RgbImage::from_fn(64, 48, |x, y| Rgb(scene(x * 2, y * 2).map(srgb)));
        let file = CameraFile {
            main: vec![(271, Value::Text("SONY".into()))],
            raw: [(254, 0), (256, 128), (257, 96), (258, 14), (259, 1), (262, 32803)]
                .map(|(tag, value)| (tag, Value::Longs(vec![value])))
                .into_iter()
                .chain([
                    (33422, Value::Bytes(vec![0, 1, 1, 2])),
                    (0x7310, Value::Shorts(vec![512; 4])),
                ])
                .collect(),
            data: sony_readings(),
            jpeg: encode_jpeg(&DynamicImage::ImageRgb8(look), 95),
            ..CameraFile::default()
        };
        file.bytes()
    }

    #[test]
    fn a_cameras_raw_file_develops_in_the_colours_of_its_own_jpeg() {
        let raw = sony_raw();
        let shown = decode(&raw, Path::new("a.ARW")).expect("developed");
        assert_eq!((shown.width(), shown.height()), (128, 96), "the sensor, not the preview");
        for (x, y) in [(16, 36), (48, 60), (80, 84), (112, 36), (100, 12)] {
            let wanted = scene(x, y).map(srgb);
            assert!(near(&shown, (x, y), wanted, 8), "{x}, {y}: {wanted:?}");
        }
        let size = |image: Option<DynamicImage>| image.map(|image| (image.width(), image.height()));
        assert_eq!(size(decode_at(&raw, Path::new("a.arw"), 32)), Some((64, 48)), "a thumbnail");
        assert_eq!(size(decode_at(&raw, Path::new("a.arw"), 2000)), Some((128, 96)));
        let picture = RgbImage::from_pixel(64, 48, Rgb([90, 90, 90]));
        let unlike = || Some(sin_raw::Look { picture, size: (128, 96) });
        assert!(sin_raw::develop(&raw, None, unlike).is_none(), "nothing to fit to");
    }

    #[test]
    fn sensor_data_kept_as_lossless_jpeg_is_no_preview() {
        let mut raw = b"II*\0 a raw file ".to_vec();
        raw.extend(jpeg(32, 24));
        raw.extend([
            0xFF, 0xD8, 0xFF, 0xC4, 0, 3, 0, 0xFF, 0xC3, 0, 11, 12, 16, 0, 16, 0, 1, 1, 0x11, 0,
        ]);
        let preview = embedded_preview(&raw).expect("a preview");
        assert_eq!(imagesize::blob_size(preview).map(|size| size.width).ok(), Some(32));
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
        // WHY: the Display P3 colours turned by LittleCMS instead
        assert!(near(&shown, (32, 24), [136, 132, 119], 4));
        assert!(near(&shown, (6, 6), [255, 0, 0], 4), "P3 red is past sRGB's");
        assert!(near(&shown, (60, 44), [20, 49, 227], 4));
        let turned = include_bytes!("../../sin-avif/tests/fixtures/turned.avif");
        let small = decode_at(turned, Path::new("turned.AVIF"), 16).expect("decoded");
        assert_eq!((small.width(), small.height()), (48, 64), "whole and upright");
        assert!(decode(&turned[..200], Path::new("cut.avif")).is_none());
    }

    #[test]
    fn high_dynamic_range_photos_are_brought_down_not_clipped() {
        let pq = include_bytes!("../../sin-avif/tests/fixtures/pq.avif");
        let shown = decode(pq, Path::new("pq.avif")).expect("decoded").into_rgb16();
        // WHY: eight bands from half a nit to 1000 of 2000; the spline flattens near the top
        let bands: Vec<u16> = (0..8).map(|band| shown.get_pixel(band * 8 + 4, 10).0[1]).collect();
        assert!(bands.windows(2).all(|two| two[0] + 300 < two[1]), "{bands:?}");
        assert!(bands[7] < 65_500, "{bands:?}");
        let [r, g, b] = shown.get_pixel(52, 2).0;
        assert!(r > g && g > b, "{r} {g} {b}: the orange patch stays orange");
        // WHY: libheif's 10-bit HLG of 0 to 1; three quarters is paper white, a little under white
        let hlg = include_bytes!("../tests/fixtures/hlg.heic");
        let shown = decode(hlg, Path::new("hlg.heic")).expect("decoded").into_rgb16();
        let bands: Vec<u16> = (0..8).map(|band| shown.get_pixel(band * 8 + 4, 8).0[1]).collect();
        assert!(bands.windows(2).all(|two| two[0] < two[1]) && bands[7] == 65_535, "{bands:?}");
        assert!((55_000..61_000).contains(&bands[4]), "{bands:?}");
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

    #[test]
    fn a_colour_is_averaged_around_a_point_and_only_inside() {
        let image =
            RgbImage::from_fn(10, 10, |x, _| if x < 5 { Rgb([200, 100, 50]) } else { Rgb([0; 3]) });
        let image = DynamicImage::ImageRgb8(image);
        let sampled = colour_at(&image, (0.15, 0.5), 1).expect("inside");
        assert!(sampled.iter().zip([200.0, 100.0, 50.0]).all(|(a, b)| (a - b).abs() < 1e-9));
        let edge = colour_at(&image, (0.45, 0.0), 1).expect("at the edge");
        assert!((edge[0] - 200.0 * 2.0 / 3.0).abs() < 1e-9, "{edge:?}");
        assert_eq!(colour_at(&image, (1.0, 1.0), 0), Some([0.0; 3]));
        assert_eq!(colour_at(&image, (1.2, 0.5), 1), None);
        assert_eq!(colour_at(&DynamicImage::new_rgb8(0, 0), (0.5, 0.5), 1), None);
    }
}
