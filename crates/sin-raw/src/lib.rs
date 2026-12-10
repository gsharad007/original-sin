//! Raw files developed from what the sensor saw. DNG, the open raw format
//! of phones and many cameras, and what Adobe's free DNG Converter makes
//! from any camera's raw files, is read here in Rust: its sensor data,
//! stored as it is or as lossless JPEG, is developed with the camera's
//! own colour matrix and white balance, to 16 bits a channel. Other raw
//! files show the JPEG the camera put inside them.

mod develop;
#[cfg(any(test, feature = "fixture"))]
pub mod fixture;
mod ljpeg;
mod sensor;
mod tiff;

use image::metadata::Orientation;
use image::{DynamicImage, imageops};

use develop::{Colour, Picture};
use tiff::Ifd;

const DNG_VERSION: u16 = 50706;
const ORIENTATION: u16 = 274;
const COLOR_MATRIX: [u16; 2] = [50721, 50722];
const ILLUMINANT: [u16; 2] = [50778, 50779];
const AS_SHOT_NEUTRAL: u16 = 50728;
const BASELINE_EXPOSURE: u16 = 50730;

/// Whether the bytes are a DNG.
pub fn is_dng(bytes: &[u8]) -> bool {
    tiff::directories(bytes)
        .is_some_and(|found| found.first().is_some_and(|ifd| ifd.has(DNG_VERSION)))
}

/// A DNG developed from its sensor data, upright and cropped as the
/// camera says; none when it is not a DNG or holds data not read here.
///
/// A picture wanted no more than half the sensor's size across is made
/// from each 2 by 2 block of the sensor, which is quicker and as sharp.
pub fn develop(bytes: &[u8], side: Option<u32>) -> Option<DynamicImage> {
    let found = tiff::directories(bytes)?;
    let main = found.first().filter(|ifd| ifd.has(DNG_VERSION))?;
    let raw = sensor::raw_directory(&found)?;
    let sensor = sensor::read(bytes, main.order(), raw)?;
    let colour = colour(main, raw)?;
    let longest = sensor.width.max(sensor.height);
    let small = side
        .and_then(|side| usize::try_from(side).ok())
        .is_some_and(|side| side.saturating_mul(2) <= longest);
    let half = small && sensor.layout != sensor::Layout::Linear;
    let planes = develop::demosaic(sensor, colour.balance, half);
    let picture = develop::rendered(&planes, &colour)?;
    let mut picture = DynamicImage::ImageRgb16(cropped(picture, raw, if half { 2.0 } else { 1.0 }));
    let orientation = main.number_at(ORIENTATION, 0).and_then(|v| u8::try_from(v).ok());
    if let Some(orientation) = orientation.and_then(Orientation::from_exif) {
        picture.apply_orientation(orientation);
    }
    Some(picture)
}

/// The camera's colours: the matrix for daylight where there is one, the
/// white balance as shot, and the brightening the camera asks for.
fn colour(main: &Ifd<'_>, raw: &Ifd<'_>) -> Option<Colour> {
    let reals = |tag: u16| main.reals(tag).or_else(|| raw.reals(tag));
    // Daylight, flash, fine weather, cloud, shade and D50 to D75.
    let daylight = |tag: u16| {
        let illuminant = main.number_at(tag, 0).or_else(|| raw.number_at(tag, 0));
        matches!(illuminant, Some(1 | 4 | 9 | 10 | 11 | 20 | 21 | 22 | 23))
    };
    let matrices: Vec<(Vec<f64>, bool)> = COLOR_MATRIX
        .iter()
        .zip(ILLUMINANT)
        .filter_map(|(&matrix, illuminant)| Some((reals(matrix)?, daylight(illuminant))))
        .filter(|(matrix, _)| matrix.len() == 9)
        .collect();
    let (matrix, _) = matrices.iter().rev().find(|(_, day)| *day).or_else(|| matrices.last())?;
    let camera_from_xyz =
        std::array::from_fn(|row| std::array::from_fn(|column| matrix[row * 3 + column]));
    let neutral =
        reals(AS_SHOT_NEUTRAL).filter(|n| n.len() == 3).map_or([1.0; 3], |n| [n[0], n[1], n[2]]);
    let exposure = reals(BASELINE_EXPOSURE).and_then(|v| v.first().copied()).unwrap_or(0.0);
    Colour::new(camera_from_xyz, neutral, exposure)
}

/// The part of the picture the camera says to show, by its default crop,
/// for a picture `scale` times smaller than the sensor.
fn cropped(picture: Picture, raw: &Ifd<'_>, scale: f64) -> Picture {
    let pair = |tag: u16| raw.reals(tag).filter(|values| values.len() == 2);
    let (Some(origin), Some(size)) = (pair(sensor::CROP_ORIGIN), pair(sensor::CROP_SIZE)) else {
        return picture;
    };
    let (width, height) = picture.dimensions();
    let (x, y) = (pixels(origin[0], scale).min(width), pixels(origin[1], scale).min(height));
    let (w, h) = (pixels(size[0], scale).min(width - x), pixels(size[1], scale).min(height - y));
    if w == 0 || h == 0 {
        return picture;
    }
    imageops::crop_imm(&picture, x, y, w, h).to_image()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u32"
)]
fn pixels(value: f64, scale: f64) -> u32 {
    (value / scale).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests;
