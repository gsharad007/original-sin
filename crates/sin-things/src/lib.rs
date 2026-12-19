//! What a photo shows, named on this computer; no picture leaves it.
//!
//! [`Namer`] runs PP-ResNet50 (Apache-2.0, from the OpenCV model zoo), which
//! sorts a picture into the 1000 ImageNet classes, and [`words`] turns its
//! answer into words to search by: the classes it is sure of, and plain
//! words such as "dog" or "beach" that gather many classes.

#![forbid(unsafe_code)]

mod words;

use image::RgbImage;
use image::imageops::FilterType;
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

pub use sin_model::Error;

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
    let square = sin_model::middle_square(picture, (SIDE, SCALED), FilterType::Triangle)
        .ok_or_else(|| Error("the picture is empty".into()))?;
    let side = usize::saturating_from(SIDE);
    let planes =
        sin_model::planes(&square, side, |colour| sin_model::centred(colour, MEAN, SPREAD));
    Ok(Tensor::from_shape(&[1, 3, side, side], &planes)?)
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

    /// The words for what the test photo shows, or `None` without the photos.
    fn seen(namer: &Namer, name: &str) -> Option<Vec<String>> {
        let picture = image::open(sin_fixtures::photo(name)?).expect("test photo").to_rgb8();
        Some(namer.name(&picture).expect("named").into_iter().map(|seen| seen.word).collect())
    }

    #[test]
    fn the_real_model_names_what_photos_show() {
        let Some(namer) = model() else { return };
        let (Some(shuttle), Some(suits)) =
            (seen(&namer, "astronaut.jpg"), seen(&namer, "pair.jpg"))
        else {
            return;
        };
        assert!(shuttle.contains(&"space shuttle".to_owned()));
        assert!(suits.contains(&"suit".to_owned()) && suits.contains(&"clothes".to_owned()));
    }
}
