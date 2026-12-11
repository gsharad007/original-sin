//! Photos the app makes from others, such as merged exposures.
//!
//! Each is saved as a 16-bit TIFF beside the photo it comes from, and
//! keeps that photo's date, place, camera and lens in its EXIF and what is
//! said of it in its XMP, so a later scan of the file finds the same.

use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use exif::experimental::Writer;
use exif::{Context, Field, In, Tag, Value};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::{ImageBuffer, Rgb};
use rayon::prelude::*;
use sin_core::{Camera, ContentHash, Dimensions, Facts, LocalSecond, MediaKind, Place, UtcSecond};

use crate::files::create_free;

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
    pub taken: Option<LocalSecond>,
    pub place: Option<Place>,
    pub camera: Option<Camera>,
    /// The packet a copy of it carries ([`sin_catalog::xmp::for_copy`]).
    pub xmp: Option<String>,
}

/// Saves `picture` beside the photo it comes from as `name (what).tif`,
/// never replacing a file, and gives back what the library needs to know
/// about the new photo.
pub fn save(root: &Path, picture: &Deep, origin: &Origin, what: &str) -> io::Result<Facts> {
    let source = root.join(&origin.relative);
    let folder = source.parent().unwrap_or(root);
    let stem = origin.relative.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Photo");
    let kept = fs::read(&source).ok().map(|bytes| kept(&bytes)).unwrap_or_default();
    let bytes = tiff(picture, &details(origin, kept))?;
    let target = create_free(folder, &format!("{stem} ({what}).tif"), &bytes)?;
    let relative = target.strip_prefix(root).unwrap_or(&target).to_path_buf();
    let content = ContentHash::from_bytes(*blake3::hash(&bytes).as_bytes());
    Ok(Facts {
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        shape: Dimensions::try_new(picture.width(), picture.height()),
        modified: now(),
        local: origin.taken,
        camera: origin.camera.clone(),
        place: origin.place,
        said: sin_engine::said_in(&bytes).map(Box::new),
        ..Facts::bare(relative, MediaKind::Photo, content)
    })
}

/// The camera and lens the photo's own EXIF names.
fn kept(bytes: &[u8]) -> Vec<Field> {
    let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else {
        return Vec::new();
    };
    let found = KEPT.iter().filter_map(|&tag| exif.get_field(tag, In::PRIMARY));
    found.map(|field| Field { ifd_num: In::PRIMARY, ..field.clone() }).collect()
}

/// What the new photo says of itself: the camera and lens kept, when it
/// was taken, where, and the packet a copy carries.
fn details(origin: &Origin, kept: Vec<Field>) -> Vec<Field> {
    let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let stamp = origin.taken.and_then(|taken| UtcSecond::from_unix(taken.unix()).exif_text());
    let taken = stamp.map(|text| field(Tag::DateTimeOriginal, Value::Ascii(vec![text.into()])));
    let packet = origin
        .xmp
        .as_ref()
        .map(|xmp| field(Tag(Context::Tiff, XMP), Value::Byte(xmp.clone().into())));
    let place = origin.place.into_iter().flat_map(sin_engine::place_fields);
    kept.into_iter().chain(taken).chain(place).chain(packet).collect()
}

/// A TIFF of the picture, its strips predicted and deflated, with the
/// details in its directories.
fn tiff(picture: &Deep, details: &[Field]) -> io::Result<Vec<u8>> {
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
    let mut writer = Writer::new();
    for field in layout.iter().chain(details) {
        writer.push_field(field);
    }
    writer.set_strips(&strips, In::PRIMARY);
    let mut file = Cursor::new(Vec::new());
    writer.write(&mut file, true).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(file.into_inner())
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
        for (at, &sample) in line.iter().enumerate() {
            let channel = &mut left[at % 3];
            bytes.extend_from_slice(&sample.wrapping_sub(*channel).to_le_bytes());
            *channel = sample;
        }
    }
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(bytes.len() / 2), Compression::new(6));
    encoder.write_all(&bytes)?;
    encoder.finish()
}

/// The time now, for a file just made.
pub(crate) fn now() -> Option<UtcSecond> {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some(UtcSecond::from_unix(i64::try_from(since.as_secs()).ok()?))
}

#[cfg(test)]
mod tests;
