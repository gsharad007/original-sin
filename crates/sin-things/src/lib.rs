//! What a photo shows, named on this computer; no picture leaves it.
//!
//! [`Namer`] runs PP-ResNet50 (Apache-2.0, from the OpenCV model zoo), which
//! sorts a picture into the 1000 ImageNet classes, and [`words`] turns its
//! answer into words to search by: the classes it is sure of, and plain
//! words such as "dog" or "beach" that gather many classes.

#![forbid(unsafe_code)]

mod words;

use std::fmt;

use image::RgbImage;
use image::imageops::{self, FilterType};
use tract_onnx::prelude::*;

use sin_cast::SaturatingFrom;
pub use words::{Seen, class_name, group_words, words};

/// The side of the square the model looks at.
const SIDE: u32 = 224;
/// Pictures are scaled so their shorter side is this, then the middle
/// square is cut out, as the model was taught.
const SCALED: u32 = 256;
/// The colour averages and spreads of the pictures the model learnt from.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];

/// What went wrong running the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<TractError> for Error {
    fn from(error: TractError) -> Self {
        Self(format!("{error:#}"))
    }
}

/// The model, ready to name what pictures show.
pub struct Namer {
    plan: std::sync::Arc<TypedRunnableModel>,
}

impl Namer {
    /// The namer from the model file's bytes.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be read.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let side = usize::saturating_from(SIDE);
        let model = tract_onnx::onnx()
            .model_for_read(&mut &bytes[..])?
            .with_input_fact(0, f32::fact([1, 3, side, side]).into())?;
        Ok(Self { plan: model.into_optimized()?.into_runnable()? })
    }

    /// The words for what the picture shows, surest first.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be run on the picture.
    pub fn name(&self, picture: &RgbImage) -> Result<Vec<Seen>, Error> {
        let outputs = self.plan.run(tvec!(blob(picture)?.into()))?;
        let scores = outputs.first().ok_or_else(|| Error("no output".into()))?;
        Ok(words(&chances(scores.try_as_plain_ram()?.as_slice::<f32>()?)))
    }
}

/// The middle square of the picture, scaled, as the model wants it: red,
/// green and blue planes, each colour centred on what the model learnt from.
fn blob(picture: &RgbImage) -> Result<Tensor, Error> {
    let square = middle(picture).ok_or_else(|| Error("the picture is empty".into()))?;
    let side = usize::saturating_from(SIDE);
    let mut planes = vec![0.0_f32; 3 * side * side];
    for (x, y, pixel) in square.enumerate_pixels() {
        let at = usize::saturating_from(y) * side + usize::saturating_from(x);
        let slots = planes.iter_mut().skip(at).step_by(side * side);
        for (((slot, value), mean), spread) in slots.zip(pixel.0).zip(MEAN).zip(SPREAD) {
            *slot = (f32::from(value) / 255.0 - mean) / spread;
        }
    }
    Ok(Tensor::from_shape(&[1, 3, side, side], &planes)?)
}

/// The picture scaled so its shorter side is [`SCALED`], with the middle
/// [`SIDE`] square cut out.
fn middle(picture: &RgbImage) -> Option<RgbImage> {
    let (width, height) = picture.dimensions();
    let shorter = width.min(height);
    if shorter == 0 {
        return None;
    }
    let scale = |side: u32| (u64::from(side) * u64::from(SCALED)).div_ceil(u64::from(shorter));
    let (across, down) = (scale(width), scale(height));
    let (across, down) = (u32::try_from(across).ok()?, u32::try_from(down).ok()?);
    let scaled = imageops::resize(picture, across.max(SIDE), down.max(SIDE), FilterType::Triangle);
    let (left, top) = ((scaled.width() - SIDE) / 2, (scaled.height() - SIDE) / 2);
    Some(imageops::crop_imm(&scaled, left, top, SIDE, SIDE).to_image())
}

/// The model's scores as chances that add up to one.
fn chances(scores: &[f32]) -> Vec<f32> {
    let highest = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let raised: Vec<f32> = scores.iter().map(|score| (score - highest).exp()).collect();
    let total: f32 = raised.iter().sum();
    raised.iter().map(|value| value / total).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_square_is_cut_from_the_scaled_picture() {
        let wide = RgbImage::from_fn(300, 100, |x, _| image::Rgb([u8::from(x >= 150), 0, 0]));
        let square = middle(&wide).expect("square");
        assert_eq!(square.dimensions(), (SIDE, SIDE));
        assert!(middle(&RgbImage::new(0, 10)).is_none());
        let tiny = middle(&RgbImage::new(3, 2)).expect("scaled up");
        assert_eq!(tiny.dimensions(), (SIDE, SIDE));
    }

    #[test]
    fn scores_become_chances() {
        let chances = chances(&[1.0, 1.0, 3.0]);
        assert!((chances.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(chances[2] > chances[0] && (chances[0] - chances[1]).abs() < 1e-6);
    }

    #[test]
    fn a_picture_becomes_three_centred_planes() {
        let grey = RgbImage::from_pixel(10, 10, image::Rgb([124, 116, 104]));
        let tensor = blob(&grey).expect("blob");
        assert_eq!(
            tensor.shape(),
            [1, 3, usize::saturating_from(SIDE), usize::saturating_from(SIDE)]
        );
        let values = tensor.try_as_plain_ram().expect("ram");
        let values = values.as_slice::<f32>().expect("floats");
        assert!(values.iter().all(|v| v.abs() < 0.01), "these greys are the averages");
    }

    #[test]
    fn rubbish_is_not_a_model() {
        assert!(Namer::from_bytes(b"not a model").is_err());
    }

    /// The real model, when `SIN_THINGS_MODEL` names its file. CI downloads
    /// it; without it the test has nothing to check.
    fn model() -> Option<Namer> {
        let path = std::env::var_os("SIN_THINGS_MODEL")?;
        let bytes = std::fs::read(path).expect("SIN_THINGS_MODEL names a readable file");
        Some(Namer::from_bytes(&bytes).expect("the model loads"))
    }

    fn seen(namer: &Namer, name: &str) -> Vec<String> {
        let path = format!("{}/../sin-faces/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let picture = image::open(path).expect("fixture").to_rgb8();
        namer.name(&picture).expect("named").into_iter().map(|seen| seen.word).collect()
    }

    #[test]
    fn the_real_model_names_what_photos_show() {
        let Some(namer) = model() else { return };
        assert!(seen(&namer, "astronaut.jpg").contains(&"space shuttle".to_owned()));
        let suits = seen(&namer, "pair.jpg");
        assert!(suits.contains(&"suit".to_owned()) && suits.contains(&"clothes".to_owned()));
    }
}
