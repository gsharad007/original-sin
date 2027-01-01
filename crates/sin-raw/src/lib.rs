//! Raw files developed from what the sensor saw, to 16 bits a channel.
//!
//! DNG, the open raw format of phones and many cameras, and what Adobe's
//! free DNG Converter makes from any camera's raw files, is developed with
//! the camera's own colour matrix and white balance. The cameras' own
//! formats carry no such matrix, so their colours are fitted to the JPEG
//! the camera put inside them: Canon's CR2 and CR3, Nikon's NEF, Sony's
//! ARW, Fujifilm's RAF, Olympus's and OM System's ORF, Panasonic's RW2,
//! which Leica has as RWL, and Pentax's PEF. Other raw files are not read
//! here.
#![forbid(unsafe_code)]

mod bits;
mod boxes;
mod camera;
mod details;
mod develop;
mod filter;
mod fit;
#[cfg(any(test, feature = "fixture"))]
pub mod fixture;
mod ljpeg;
mod look;
#[cfg(test)]
mod scene;
mod sensor;
mod size;
mod tiff;

use image::metadata::Orientation;
use image::{DynamicImage, imageops};

/// Coded data as every kind of JPEG keeps it.
pub mod coded {
    pub use crate::bits::Reader;
    pub use crate::ljpeg::codes::{Table, pieces};
    pub use crate::ljpeg::extended;
}

pub use boxes::boxes;
pub use details::details;
use develop::{Colour, Picture};
use fit::Region;
pub use look::Look;
use sensor::Sensor;
use sin_cast::{NearestFrom, SaturatingFrom};
pub use size::size;
use tiff::Ifd;

const DNG_VERSION: u16 = 50706;
const ORIENTATION: u16 = 274;
const COLOR_MATRIX: [u16; 2] = [50721, 50722];
const ILLUMINANT: [u16; 2] = [50778, 50779];
const AS_SHOT_NEUTRAL: u16 = 50728;
const BASELINE_EXPOSURE: u16 = 50730;

/// Whether the bytes are a DNG.
#[must_use]
pub fn is_dng(bytes: &[u8]) -> bool {
    tiff::directories(bytes)
        .is_some_and(|found| found.first().is_some_and(|ifd| ifd.has(DNG_VERSION)))
}

/// A raw file developed from its sensor data, upright and cropped as the
/// camera says; none when it holds data not read here.
///
/// `look` gives the camera's own JPEG. It is asked for only for the camera
/// formats, whose colours are fitted to it, and when they cannot be the
/// file is refused.
///
/// A picture wanted no more than half the sensor's size across (a third
/// for Fujifilm's X-Trans) is made from each block of the sensor's filter,
/// which is quicker and as sharp.
pub fn develop(
    bytes: &[u8],
    side: Option<u32>,
    look: impl FnOnce() -> Option<Look>,
) -> Option<DynamicImage> {
    let found = tiff::directories(bytes).unwrap_or_default();
    let is_dng = found.first().is_some_and(|main| main.has(DNG_VERSION));
    let file = (bytes, &found[..]);
    let picture = if is_dng { dng(file, side) } else { from_camera(file, side, look) };
    let mut picture = DynamicImage::ImageRgb16(picture?);
    let turned = orientation(file).unwrap_or(Orientation::NoTransforms);
    picture.apply_orientation(turned);
    Some(picture)
}

/// A file's bytes and its directories.
type File<'a> = (&'a [u8], &'a [Ifd<'a>]);

/// How the file says the picture is to be turned.
fn orientation((bytes, found): File<'_>) -> Option<Orientation> {
    let tagged = |main: &Ifd<'_>| main.number_at(ORIENTATION, 0);
    let turned = found.first().map_or_else(|| camera::said::orientation(bytes), tagged);
    Orientation::from_exif(u8::try_from(turned?).ok()?)
}

/// Whether a picture `side` across is no bigger than one with a pixel for
/// each `block` of the sensor's places across.
fn small(side: Option<u32>, (width, height): (usize, usize), block: usize) -> bool {
    side.and_then(|side| usize::try_from(side).ok())
        .is_some_and(|side| side.saturating_mul(block) <= width.max(height))
}

fn dng((bytes, found): File<'_>, side: Option<u32>) -> Option<Picture> {
    let main = found.first()?;
    let raw = sensor::raw_directory(found)?;
    let sensor = sensor::read(bytes, main.order(), raw)?;
    let (picture, scale) = rendered(sensor, &colour(main, raw)?, side)?;
    Some(cropped(picture, raw, f64::nearest_from(scale)))
}

/// The sensor's picture, and how many times smaller it is than the sensor.
fn rendered(sensor: Sensor, colour: &Colour, side: Option<u32>) -> Option<(Picture, usize)> {
    let block = sensor.layout.block();
    let small = small(side, (sensor.width, sensor.height), block);
    let planes = develop::demosaic(sensor, colour.balance, small);
    Some((develop::rendered(&planes, colour)?, if small { block } else { 1 }))
}

/// A camera's own format, its colours fitted to its JPEG, cropped to
/// what that JPEG shows.
fn from_camera<L>(file: File<'_>, side: Option<u32>, look: L) -> Option<Picture>
where
    L: FnOnce() -> Option<Look>,
{
    let camera = camera::read(file.0, file.1)?;
    let (readings, white) = (&camera.readings, camera.readings.white(camera.bits));
    let look = look()?.laid((readings.width, readings.height), orientation(file));
    let region = Region::of(readings.width, readings.height, look.size)?;
    let fitted = fit::fit(readings, region, &look.picture, camera.black, white)?;
    let sensor = camera.readings.sensor(fitted.black, white);
    let (picture, scale) = rendered(sensor, &fitted.colour, side)?;
    cut_to(&picture, region, scale)
}

/// The picture cut to the region, measured on a sensor `scale` times as
/// wide.
fn cut_to(picture: &Picture, region: Region, scale: usize) -> Option<Picture> {
    let part = |v: usize| u32::try_from(v / scale).ok();
    let (x, y) = (part(region.left)?, part(region.top)?);
    let w = part(region.width)?.min(picture.width() - x);
    let h = part(region.height)?.min(picture.height() - y);
    Some(imageops::crop_imm(picture, x, y, w.max(1), h.max(1)).to_image())
}

/// The camera's colours: the matrix for daylight where there is one, the
/// white balance as shot, and the brightening the camera asks for.
fn colour(main: &Ifd<'_>, raw: &Ifd<'_>) -> Option<Colour> {
    let reals = |tag: u16| main.reals(tag).or_else(|| raw.reals(tag));
    // WHY: daylight, flash, fine weather, cloud, shade and D50 to D75
    let daylight = |tag: u16| {
        let illuminant = main.number_at(tag, 0).or_else(|| raw.number_at(tag, 0));
        matches!(illuminant, Some(1 | 4 | 9 | 10 | 11 | 20 | 21 | 22 | 23))
    };
    let matrices: Vec<([f64; 9], bool)> = COLOR_MATRIX
        .iter()
        .zip(ILLUMINANT)
        .filter_map(|(&matrix, illuminant)| Some((reals(matrix)?, daylight(illuminant))))
        .filter_map(|(matrix, day)| Some((<[f64; 9]>::try_from(matrix).ok()?, day)))
        .collect();
    let (matrix, _) = matrices.iter().rev().find(|(_, day)| *day).or_else(|| matrices.last())?;
    let camera_from_xyz: [[f64; 3]; 3] = matrix.as_chunks::<3>().0.try_into().ok()?;
    let neutral =
        reals(AS_SHOT_NEUTRAL).and_then(|n| <[f64; 3]>::try_from(n).ok()).unwrap_or([1.0; 3]);
    let exposure = reals(BASELINE_EXPOSURE).and_then(|v| v.first().copied()).unwrap_or(0.0);
    Colour::new(camera_from_xyz, neutral, exposure)
}

/// The part of the picture the camera says to show, by its default crop,
/// for a picture `scale` times smaller than the sensor.
fn cropped(picture: Picture, raw: &Ifd<'_>, scale: f64) -> Picture {
    let pair = |tag: u16| raw.reals(tag).and_then(|values| <[f64; 2]>::try_from(values).ok());
    let (Some([left, top]), Some([wide, tall])) =
        (pair(sensor::CROP_ORIGIN), pair(sensor::CROP_SIZE))
    else {
        return picture;
    };
    let (width, height) = picture.dimensions();
    let (x, y) = (pixels(left, scale).min(width), pixels(top, scale).min(height));
    let (w, h) = (pixels(wide, scale).min(width - x), pixels(tall, scale).min(height - y));
    if w == 0 || h == 0 {
        return picture;
    }
    imageops::crop_imm(&picture, x, y, w, h).to_image()
}

fn pixels(value: f64, scale: f64) -> u32 {
    u32::saturating_from((value / scale).round().clamp(0.0, f64::from(u32::MAX)))
}

#[cfg(test)]
mod tests;
