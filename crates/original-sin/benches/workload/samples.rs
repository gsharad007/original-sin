//! Photos and libraries made up to work on, the same on every run.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use exif::{In, Tag, Value};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use sin_cast::SaturatingFrom as _;
use sin_catalog::{Albums, Catalog, Entry, Meta};
use sin_core::{ContentHash, Facts, LocalSecond, MediaKind, Place, VisualHash};
use sin_engine::fixture::{text, with_exif};
use sin_imaging::picture::encode_jpeg;

use super::Done;

/// A 12-megapixel camera's picture.
pub(super) const WHOLE: (u32, u32) = (4032, 3024);

/// Numbers with no pattern to them, by Marsaglia's xorshift.
pub(super) struct Chance(u64);

impl Chance {
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub(super) const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number under `most`.
    pub(super) const fn under(&mut self, most: u64) -> u64 {
        (self.next() >> 11) % most
    }
}

/// A picture as a camera gives it: skies, edges, texture and noise.
pub(super) fn scene((width, height): (u32, u32), seed: u64) -> RgbImage {
    let mut chance = Chance::new(seed);
    let shift = f64::from(u32::saturating_from(seed % 1000));
    RgbImage::from_fn(width, height, |x, y| {
        let (u, v) = (f64::from(x) / f64::from(width), f64::from(y) / f64::from(height));
        let hills = 0.05f64.mul_add(u.mul_add(9.0, shift).sin(), 0.55);
        let fine = f64::from(x).mul_add(0.35, shift).sin() * (f64::from(y) * 0.27).cos();
        let [red, green, blue] = if v < hills {
            [80.0f64.mul_add(v, 90.0), 70.0f64.mul_add(v, 140.0), 30.0f64.mul_add(-v, 225.0)]
        } else {
            [45.0f64.mul_add(fine, 70.0), 55.0f64.mul_add(fine, 95.0), 25.0f64.mul_add(fine, 45.0)]
        };
        let noise = f64::from(u32::saturating_from(chance.under(13))) - 6.0;
        Rgb([red, green, blue].map(|level| u8::saturating_from((level + noise).clamp(0.0, 255.0))))
    })
}

/// A scene as a camera's JPEG, dated and placed.
pub(super) fn camera_jpeg(size: (u32, u32), seed: u64) -> Vec<u8> {
    let jpeg = encode_jpeg(&DynamicImage::ImageRgb8(scene(size, seed)), 92);
    dated(&jpeg, seed)
}

/// A JPEG with the Exif of a camera, taken at a time `seed` says.
pub(super) fn dated(jpeg: &[u8], seed: u64) -> Vec<u8> {
    let orientation =
        exif::Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![1]) };
    let fields = [
        text(Tag::Make, "Google"),
        text(Tag::Model, "Pixel 7"),
        text(Tag::DateTimeOriginal, &when(seed)),
        text(Tag::OffsetTimeOriginal, "+01:00"),
        orientation,
    ];
    with_exif(jpeg, &fields)
}

fn when(seed: u64) -> String {
    let mut chance = Chance::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let (year, month, day) = (2005 + chance.under(20), 1 + chance.under(12), 1 + chance.under(28));
    let (hour, minute, second) = (chance.under(24), chance.under(60), chance.under(60));
    format!("{year}:{month:02}:{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// A picture in another format.
pub(super) fn encoded(picture: &RgbImage, format: ImageFormat) -> Done<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format)?;
    Ok(bytes.into_inner())
}

/// A folder of `count` small photos by year and day, one in ten with a
/// sidecar.
pub(super) fn write_library(root: &Path, count: u64) -> Done {
    let small = encode_jpeg(&DynamicImage::ImageRgb8(scene((160, 120), 1)), 80);
    for seed in 0..count {
        let bytes = [dated(&small, seed), seed.to_le_bytes().to_vec()].concat();
        let taken = when(seed);
        let day = taken.get(..10).unwrap_or_default().replace(':', "-");
        let folder = root.join(day.get(..4).unwrap_or_default()).join(&day);
        fs::create_dir_all(&folder)?;
        let name = format!("IMG_{seed:05}.jpg");
        fs::write(folder.join(&name), bytes)?;
        if seed.is_multiple_of(10) {
            let relative = folder.strip_prefix(root)?.join(&name);
            sin_library::write_meta(root, &relative, &said(seed))?;
        }
    }
    Ok(())
}

/// What a user said of a photo.
fn said(seed: u64) -> Meta {
    let mut chance = Chance::new(seed);
    let words = ["beach", "family", "garden", "snow", "birthday", "city"];
    let word = words.get(usize::saturating_from(chance.under(6))).copied().unwrap_or_default();
    Meta { caption: Some(format!("A day at the {word}")), ..Meta::default() }
}

/// A catalog of `count` photos in memory, as a long-kept library has.
pub(super) fn catalog(count: u64) -> Catalog {
    Catalog::new((0..count).map(entry).collect(), Albums::default())
}

fn entry(seed: u64) -> Entry {
    let mut chance = Chance::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5151);
    let taken = when(seed);
    let day = taken.get(..10).unwrap_or_default().replace(':', "-");
    let year = day.get(..4).unwrap_or_default();
    let path = format!("{year}/{day}/IMG_{seed:06}.jpg").into();
    let mut hash = [0; 32];
    hash.as_chunks_mut::<8>().0.iter_mut().for_each(|part| *part = chance.next().to_le_bytes());
    let place = Place::try_new(spread(&mut chance, 60), spread(&mut chance, 170), None);
    let facts = Facts {
        local: LocalSecond::parse_exif(&taken),
        place: place.filter(|_| !seed.is_multiple_of(3)),
        visual: Some(VisualHash::from_bits(chance.next())),
        bytes: 2_000_000 + chance.under(6_000_000),
        ..Facts::bare(path, MediaKind::Photo, ContentHash::from_bytes(hash))
    };
    let meta = if seed.is_multiple_of(5) { said(seed) } else { Meta::default() };
    Entry::new(facts, meta)
}

/// A number of degrees within `most` either way of nothing.
fn spread(chance: &mut Chance, most: u32) -> f64 {
    let whole = f64::from(u32::saturating_from(chance.under(1_000_000)));
    (whole / 500_000.0 - 1.0) * f64::from(most)
}
