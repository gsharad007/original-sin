//! Photos the app makes from others, such as merged exposures and
//! panoramas.
//!
//! Each is saved beside the photo it comes from, as a 16-bit TIFF or a
//! JPEG, and keeps that photo's date, place, camera and lens in its EXIF
//! and what is said of it in its XMP, so a later scan of the file finds
//! the same. Its XMP also says how it was made and from which photos.

use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use exif::experimental::Writer;
use exif::{Context, Field, In, Tag, Value};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageBuffer, Rgb, RgbImage};
use rayon::prelude::*;
use sin_catalog::{Develop, Making, Original, Rotation};
use sin_core::{Camera, ContentHash, Dimensions, Facts, LocalSecond, MediaKind, Place, UtcSecond};

use sin_imaging::files::create_free;
use sin_imaging::picture::{decode, rotated};

/// A picture of 16 bits a channel, with no alpha.
pub type Deep = ImageBuffer<Rgb<u16>, Vec<u16>>;

/// Rows in each compressed strip of the TIFF.
const ROWS: u32 = 32;
/// TIFF's tag for an XMP packet.
const XMP: u16 = 700;
/// TIFF's tag for how samples are predicted before compression.
const PREDICTOR: u16 = 0x13D;
/// Each sample stored as its difference from the one to its left.
const HORIZONTAL: u16 = 2;
/// Adobe's Deflate: each strip one zlib stream.
const DEFLATE: u16 = 8;
const RGB: u16 = 2;
/// How finely a JPEG is kept.
const QUALITY: u8 = 92;
/// The segment of a JPEG that holds its EXIF.
const APP1: u8 = 0xE1;
/// The EXIF fields a made photo keeps from the photo it comes from.
const KEPT: [Tag; 6] = [
    Tag::Make,
    Tag::Model,
    Tag::LensMake,
    Tag::LensModel,
    Tag::FocalLength,
    Tag::FocalLengthIn35mmFilm,
];

/// What a made photo keeps of the photo it comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// That photo, relative to the library: the new one is saved beside
    /// it and named after it.
    pub relative: PathBuf,
    /// When that photo was taken.
    pub taken: Option<LocalSecond>,
    /// Where it was taken.
    pub place: Option<Place>,
    /// The camera that took it.
    pub camera: Option<Camera>,
    /// The packet a copy of it carries ([`sin_catalog::xmp::for_copy`]).
    pub xmp: Option<String>,
}

/// A photo a new one is made from: how it is turned, and what the new one
/// keeps of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The hash of the photo's bytes.
    pub content: ContentHash,
    /// How the photo is turned.
    pub rotation: Rotation,
    /// What the new photo keeps of it.
    pub origin: Origin,
}

impl Source {
    /// The photo as the record of what is made from it keeps it: turned,
    /// but not edited, as what is made from it is made from it unedited.
    #[must_use]
    pub fn original(&self) -> Original {
        let edits = (self.rotation, Develop::default());
        Original::new(&self.origin.relative, self.content, edits)
    }
}

/// How something is made of all these photos, the others fitted to the
/// one at `reference`.
#[must_use]
pub fn of_all(what: &str, sources: &[Source], reference: usize) -> Making {
    let originals = sources.iter().map(Source::original).collect();
    Making::new(what, originals).with("Reference", &(reference + 1))
}

/// How a made photo is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// A 16-bit TIFF, losslessly compressed, for a picture to edit further.
    Tiff,
    /// A JPEG, for a large picture to look at and share.
    Jpeg,
}

/// Saves `picture` beside the photo it comes from as `name (what).tif` or
/// `.jpg`, saying how it was made and never replacing a file, and gives
/// back what the library needs to know about the new photo.
///
/// # Errors
///
/// Fails when the picture cannot be encoded or written.
pub fn save(
    root: &Path,
    picture: &Deep,
    origin: &Origin,
    making: &Making,
    format: Format,
) -> io::Result<Facts> {
    let source = root.join(&origin.relative);
    let folder = source.parent().unwrap_or(root);
    let stem = origin.relative.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Photo");
    let kept = fs::read(&source).ok().map(|bytes| kept(&bytes)).unwrap_or_default();
    let said = (origin.xmp.as_deref(), making);
    let (bytes, extension) = encoded(picture, &details(origin, kept), said, format)?;
    let name = format!("{stem} ({}).{extension}", making.what);
    let facts = written(root, (folder, &name), (&bytes, picture.dimensions()))?;
    Ok(Facts {
        local: origin.taken,
        camera: origin.camera.clone(),
        place: origin.place,
        said: sin_engine::said_in(&bytes).map(Box::new),
        ..facts
    })
}

/// Writes a new photo's bytes under a free name in the folder, and gives
/// back what the library first knows of it: its size, shape and time.
///
/// # Errors
///
/// Fails when the file cannot be written.
pub fn written(
    root: &Path,
    (folder, name): (&Path, &str),
    (bytes, (width, height)): (&[u8], (u32, u32)),
) -> io::Result<Facts> {
    let target = create_free(folder, name, bytes)?;
    let relative = target.strip_prefix(root).unwrap_or(&target).to_path_buf();
    let content = ContentHash::from_bytes(*blake3::hash(bytes).as_bytes());
    Ok(Facts {
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        shape: Dimensions::try_new(width, height),
        modified: now(),
        ..Facts::bare(relative, MediaKind::Photo, content)
    })
}

/// The camera and lens the photo's own EXIF names.
fn kept(bytes: &[u8]) -> Vec<Field> {
    let Some(exif) = sin_engine::exif_in(bytes) else { return Vec::new() };
    let found = KEPT.iter().filter_map(|&tag| exif.get_field(tag, In::PRIMARY));
    found.map(|field| Field { ifd_num: In::PRIMARY, ..field.clone() }).collect()
}

/// The packet a new photo keeps, if any, and how the photo was made.
type Said<'a> = (Option<&'a str>, &'a Making);

/// The file's bytes, and the extension its name takes.
fn encoded(
    picture: &Deep,
    details: &[Field],
    said: Said<'_>,
    format: Format,
) -> io::Result<(Vec<u8>, &'static str)> {
    Ok(match format {
        Format::Tiff => (tiff(picture, details, said)?, "tif"),
        Format::Jpeg => (jpeg(picture, details, said)?, "jpg"),
    })
}

/// The photo turned as it is shown, at 16 bits a channel.
///
/// # Errors
///
/// When it cannot be read, saying which it is.
pub fn read(root: &Path, source: &Source) -> Result<Deep, String> {
    let relative = &source.origin.relative;
    let unread = || format!("{} could not be read.", relative.display());
    let path = root.join(relative);
    let bytes = fs::read(&path).map_err(|_| unread())?;
    let picture = decode(&bytes, &path).ok_or_else(unread)?;
    Ok(rotated(picture, source.rotation).into_rgb16())
}

/// What the new photo says of itself in its EXIF: the camera and lens
/// kept, when it was taken and where.
fn details(origin: &Origin, kept: Vec<Field>) -> Vec<Field> {
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let stamp = origin.taken.and_then(|taken| UtcSecond::from_unix(taken.unix()).exif_text());
    let taken = stamp.map(|text| field(Tag::DateTimeOriginal, Value::Ascii(vec![text.into()])));
    let place = origin.place.into_iter().flat_map(sin_engine::place_fields);
    kept.into_iter().chain(taken).chain(place).collect()
}

/// A JPEG of the picture, its EXIF holding the details and its XMP the
/// packet and how it was made.
fn jpeg(picture: &Deep, details: &[Field], (packet, making): Said<'_>) -> io::Result<Vec<u8>> {
    let samples = picture.as_raw().par_iter().map(|&sample| eight_bit(sample)).collect();
    let eight = RgbImage::from_raw(picture.width(), picture.height(), samples)
        .ok_or_else(|| io::Error::other("the picture's size"))?;
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, QUALITY)
        .encode_image(&eight)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let bytes = crate::embed::embed(&bytes, packet, making).map_err(io::Error::other)?;
    if details.is_empty() {
        return Ok(bytes);
    }
    let exif = exif_segment(details)?;
    let (start, rest) = bytes.split_at(crate::embed::after_jfif(&bytes).min(bytes.len()));
    Ok([start, &exif, rest].concat())
}

/// A JPEG segment holding the details as EXIF.
fn exif_segment(details: &[Field]) -> io::Result<Vec<u8>> {
    let payload = [&b"Exif\0\0"[..], &exif_of(details)?].concat();
    let length = u16::try_from(payload.len() + 2).map_err(io::Error::other)?;
    Ok([&[0xFF, APP1][..], &length.to_be_bytes(), &payload].concat())
}

fn exif_of(details: &[Field]) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new();
    for field in details {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(tiff.into_inner())
}

/// A 16-bit sample at 8 bits, rounded.
fn eight_bit(sample: u16) -> u8 {
    u8::try_from((u32::from(sample) * 255 + 32_767) / 65_535).unwrap_or(u8::MAX)
}

/// A TIFF of the picture, its strips predicted and deflated, with the
/// details, the packet and how it was made in its directories.
fn tiff(picture: &Deep, details: &[Field], (packet, making): Said<'_>) -> io::Result<Vec<u8>> {
    let (width, height) = picture.dimensions();
    let row = usize::try_from(width).unwrap_or(usize::MAX).saturating_mul(3).max(1);
    let rows = usize::try_from(ROWS).unwrap_or(1);
    let strips: Vec<Vec<u8>> = picture
        .as_raw()
        .par_chunks(row.saturating_mul(rows))
        .map(|samples| strip(samples, row))
        .collect::<io::Result<_>>()?;
    let strips: Vec<&[u8]> = strips.iter().map(Vec::as_slice).collect();
    let layout = layout(width, height);
    let packet = xmp_field(&sin_catalog::xmp::telling(packet, making));
    let mut writer = Writer::new();
    for field in layout.iter().chain(details).chain([&packet]) {
        writer.push_field(field);
    }
    writer.set_strips(&strips, In::PRIMARY);
    let mut file = Cursor::new(Vec::new());
    writer.write(&mut file, true).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(file.into_inner())
}

/// The TIFF field that holds an XMP packet.
fn xmp_field(packet: &str) -> Field {
    Field {
        tag: Tag(Context::Tiff, XMP),
        ifd_num: In::PRIMARY,
        value: Value::Byte(packet.as_bytes().to_vec()),
    }
}

/// How the pixels are laid out: 16-bit RGB, chunky, in strips of [`ROWS`].
fn layout(width: u32, height: u32) -> [Field; 9] {
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let short = |tag, value: u16| field(tag, Value::Short(vec![value]));
    [
        field(Tag::ImageWidth, Value::Long(vec![width])),
        field(Tag::ImageLength, Value::Long(vec![height])),
        field(Tag::BitsPerSample, Value::Short(vec![16; 3])),
        short(Tag::Compression, DEFLATE),
        short(Tag::PhotometricInterpretation, RGB),
        short(Tag::SamplesPerPixel, 3),
        field(Tag::RowsPerStrip, Value::Long(vec![ROWS])),
        short(Tag::PlanarConfiguration, 1),
        short(Tag(Context::Tiff, PREDICTOR), HORIZONTAL),
    ]
}

/// One strip: each sample less the one of its channel to its left, little
/// end first, deflated.
fn strip(samples: &[u16], row: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for line in samples.chunks(row) {
        let mut left = [0_u16; 3];
        for (&sample, channel) in line.chunks(3).flat_map(|pixel| pixel.iter().zip(0..3)) {
            let before = left.get_mut(channel).map_or(0, |was| std::mem::replace(was, sample));
            bytes.extend_from_slice(&sample.wrapping_sub(before).to_le_bytes());
        }
    }
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(bytes.len() / 2), Compression::new(6));
    encoder.write_all(&bytes)?;
    encoder.finish()
}

/// The time now, for a file just made.
pub(crate) fn now() -> Option<UtcSecond> {
    let since = sin_imaging::clock::now().duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some(UtcSecond::from_unix(i64::try_from(since.as_secs()).ok()?))
}

#[cfg(test)]
mod tests;
