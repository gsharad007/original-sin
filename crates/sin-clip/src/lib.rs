//! Photos and typed descriptions compared on this computer; no picture
//! or word leaves it.
//!
//! CLIP learnt from hundreds of millions of pictures and their captions
//! to put a picture and a description of it close together. [`Seer`]
//! turns a picture into a point, [`Reader`] turns a description into a
//! point, and [`likeness`] says how close two points are.
//!
//! The model is `OpenCLIP`'s `ViT-B-32` trained on LAION-400M (MIT
//! licence), read from its `PyTorch` checkpoint by this crate's own reader, which
//! runs nothing from the file.

#![forbid(unsafe_code)]

mod bpe;
mod model;
mod pickle;
mod weights;

use std::fmt;
use std::path::Path;

use image::RgbImage;
use image::imageops::{self, FilterType};
use sin_cast::SaturatingFrom;

/// The colour averages and spreads of the pictures CLIP learnt from.
const MEAN: [f32; 3] = [0.481_454_7, 0.457_827_5, 0.408_210_7];
const SPREAD: [f32; 3] = [0.268_629_5, 0.261_302_6, 0.275_777_1];

/// What went wrong reading or running the model.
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

/// How alike a picture and a description are: the cosine of the angle
/// between their points, near 0.3 for a good match and 0.15 for none.
#[must_use]
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The picture half of the model.
pub struct Seer {
    vision: model::Vision,
}

impl Seer {
    /// Reads only the picture half of the checkpoint.
    ///
    /// # Errors
    ///
    /// Fails when the checkpoint cannot be read or lacks the picture half.
    pub fn open(checkpoint: &Path) -> Result<Self, Error> {
        let mut weights = weights::Weights::read(checkpoint, &|name| name.starts_with("visual."))?;
        Ok(Self { vision: model::Vision::load(&mut weights)? })
    }

    /// A point for each picture.
    #[must_use]
    pub fn see(&self, pictures: &[RgbImage]) -> Vec<Vec<f32>> {
        let planes: Vec<Vec<f32>> = pictures.iter().map(|p| planes(p, self.vision.side)).collect();
        self.vision.embed(&planes)
    }
}

/// The text half of the model, with its vocabulary.
pub struct Reader {
    text: model::Text,
    bpe: bpe::Bpe,
}

impl Reader {
    /// Reads only the text half of the checkpoint, and the gzipped
    /// vocabulary CLIP was published with.
    ///
    /// # Errors
    ///
    /// Fails when the checkpoint or the vocabulary cannot be read.
    pub fn open(checkpoint: &Path, vocabulary: &[u8]) -> Result<Self, Error> {
        let mut weights = weights::Weights::read(checkpoint, &|name| !name.starts_with("visual."))?;
        Ok(Self { text: model::Text::load(&mut weights)?, bpe: bpe::Bpe::from_gzip(vocabulary)? })
    }

    /// The point for a description.
    #[must_use]
    pub fn read(&self, description: &str) -> Vec<f32> {
        self.text.embed(&self.bpe.encode(description))
    }
}

/// The middle square of the picture, its shorter side scaled to `side`,
/// as red, green and blue planes centred on what CLIP learnt from.
fn planes(picture: &RgbImage, side: usize) -> Vec<f32> {
    let target = u32::try_from(side).unwrap_or(224);
    let (width, height) = picture.dimensions();
    let shorter = width.min(height).max(1);
    let scale = |n: u32| (u64::from(n) * u64::from(target)).div_ceil(u64::from(shorter));
    let (w, h) = (scale(width), scale(height));
    let (w, h) = (u32::try_from(w).unwrap_or(target), u32::try_from(h).unwrap_or(target));
    let resized = imageops::resize(picture, w.max(target), h.max(target), FilterType::CatmullRom);
    let (left, top) = ((resized.width() - target) / 2, (resized.height() - target) / 2);
    let square = imageops::crop_imm(&resized, left, top, target, target).to_image();
    let mut out = vec![0.0; 3 * side * side];
    for (x, y, pixel) in square.enumerate_pixels() {
        let at = usize::saturating_from(y) * side + usize::saturating_from(x);
        let slots = out.iter_mut().skip(at).step_by(side * side);
        for (((slot, value), mean), spread) in slots.zip(pixel.0).zip(MEAN).zip(SPREAD) {
            *slot = (f32::from(value) / 255.0 - mean) / spread;
        }
    }
    out
}

#[cfg(test)]
mod tests;
