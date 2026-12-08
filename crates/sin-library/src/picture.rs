//! Decoding for the screen: turned the right way up, raw files through their
//! embedded preview, thumbnails cached by content hash.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{In, Tag};
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use sin_catalog::Rotation;
use sin_core::{ContentHash, VisualHash};

use crate::files::replace;

pub const THUMB_SIDE: u32 = 256;
const THUMB_QUALITY: u8 = 82;
const MAX_PREVIEW_CANDIDATES: usize = 256;

const RAW: [&str; 9] = ["dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef"];

pub fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RAW.iter().any(|r| r.eq_ignore_ascii_case(e)))
}

/// Decodes a photo and applies its own orientation. Raw files show the
/// largest JPEG preview the camera embedded in them.
pub fn decode(bytes: &[u8], path: &Path) -> Option<DynamicImage> {
    if is_raw(path) {
        decode_preview(bytes).or_else(|| decode_plain(bytes))
    } else {
        decode_plain(bytes).or_else(|| decode_preview(bytes))
    }
}

fn decode_plain(bytes: &[u8]) -> Option<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.format()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Some(image)
}

fn decode_preview(bytes: &[u8]) -> Option<DynamicImage> {
    let preview = embedded_preview(bytes)?;
    let mut image = image::load_from_memory_with_format(preview, ImageFormat::Jpeg).ok()?;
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
    if image.width() <= side && image.height() <= side {
        image
    } else {
        image.resize(side, side, FilterType::Triangle)
    }
}

pub fn thumbnail_file(cache: &Path, content: ContentHash) -> PathBuf {
    let hex = content.to_string();
    cache.join("thumbs").join(&hex[..2]).join(format!("{hex}.jpg"))
}

/// A small picture of the photo, from the cache when it was made before.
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
        return Some(image.to_rgba8());
    }
    let path = root.join(relative);
    let small = decode(&fs::read(&path).ok()?, &path)?.thumbnail(THUMB_SIDE, THUMB_SIDE);
    if let Some(file) = file {
        drop(replace(&file, &encode_jpeg(&small, THUMB_QUALITY)));
    }
    Some(small.to_rgba8())
}

/// The photo at a size that fits the screen, turned as the user asked.
pub fn display(root: &Path, relative: &Path, side: u32, rotation: Rotation) -> Option<RgbaImage> {
    let path = root.join(relative);
    let image = decode(&fs::read(&path).ok()?, &path)?;
    Some(rotated(fitted(image, side), rotation).to_rgba8())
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
    fn display_fits_and_turns() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), jpeg(300, 100)).expect("write");
        let shown = display(root.path(), Path::new("a.jpg"), 150, Rotation::quarter_turns(1))
            .expect("shown");
        assert_eq!(shown.dimensions(), (50, 150));
        assert!(display(root.path(), Path::new("gone.jpg"), 150, Rotation::default()).is_none());
        fs::write(root.path().join("bad.jpg"), b"not a picture").expect("write");
        assert!(display(root.path(), Path::new("bad.jpg"), 150, Rotation::default()).is_none());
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
