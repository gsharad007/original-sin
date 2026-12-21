//! What the crates that run models on this computer share: the one error
//! a model gives, and pictures laid out the way a model reads them.

#![forbid(unsafe_code)]

use std::fmt;

use image::RgbImage;
use image::imageops::{self, FilterType};
use sin_cast::SaturatingFrom;

/// What went wrong reading or running a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self(format!("the model file could not be read ({error})"))
    }
}

#[cfg(feature = "tract")]
impl From<tract_onnx::prelude::TractError> for Error {
    fn from(error: tract_onnx::prelude::TractError) -> Self {
        Self(format!("{error:#}"))
    }
}

/// The picture as three planes, one per colour, in a square `side` wide.
///
/// `value` turns each pixel's red, green and blue into the three numbers
/// the planes hold, and what the picture does not cover stays nought.
#[must_use]
pub fn planes(picture: &RgbImage, side: usize, value: impl Fn([u8; 3]) -> [f32; 3]) -> Vec<f32> {
    let area = side * side;
    let mut planes = vec![0.0_f32; 3 * area];
    for (x, y, pixel) in picture.enumerate_pixels() {
        let (x, y) = (usize::saturating_from(x), usize::saturating_from(y));
        if x >= side || y >= side {
            continue;
        }
        let slots = planes.iter_mut().skip(y * side + x).step_by(area);
        for (slot, number) in slots.zip(value(pixel.0)) {
            *slot = number;
        }
    }
    planes
}

/// The [`planes`] of the picture as a tensor of one picture, the shape a
/// model run through tract takes.
///
/// # Errors
///
/// Fails when tract cannot shape the planes.
#[cfg(feature = "tract")]
pub fn tensor(
    picture: &RgbImage,
    side: usize,
    value: impl Fn([u8; 3]) -> [f32; 3],
) -> Result<tract_onnx::prelude::Tensor, Error> {
    let planes = planes(picture, side, value);
    Ok(tract_onnx::prelude::Tensor::from_shape(&[1, 3, side, side], &planes)?)
}

/// A pixel's red, green and blue, each from 0 to 1, less the colour's
/// average and over its spread among the pictures the model learnt from.
#[must_use]
pub fn centred(colour: [u8; 3], mean: [f32; 3], spread: [f32; 3]) -> [f32; 3] {
    let mut centred = [0.0; 3];
    for (((slot, value), mean), spread) in centred.iter_mut().zip(colour).zip(mean).zip(spread) {
        *slot = (f32::from(value) / 255.0 - mean) / spread;
    }
    centred
}

/// The picture scaled so its shorter side is `scaled`, with the middle
/// square `side` wide cut out; none if the picture is empty.
#[must_use]
pub fn middle_square(
    picture: &RgbImage,
    (side, scaled): (u32, u32),
    filter: FilterType,
) -> Option<RgbImage> {
    let (width, height) = picture.dimensions();
    let shorter = width.min(height);
    if shorter == 0 {
        return None;
    }
    let scale = |length: u32| (u64::from(length) * u64::from(scaled)).div_ceil(u64::from(shorter));
    let (across, down) = (u32::try_from(scale(width)).ok()?, u32::try_from(scale(height)).ok()?);
    let resized = imageops::resize(picture, across.max(side), down.max(side), filter);
    let (left, top) = ((resized.width() - side) / 2, (resized.height() - side) / 2);
    Some(imageops::crop_imm(&resized, left, top, side, side).to_image())
}

#[cfg(test)]
mod tests;
