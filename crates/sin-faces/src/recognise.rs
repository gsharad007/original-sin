//! Telling people apart with SFace (Apache-2.0 licence): each face becomes
//! a signature, and faces of one person have signatures that point the
//! same way. The model is 39 MB, so it is downloaded once on request.

use image::RgbImage;
use tract_onnx::prelude::*;

use crate::align::{SIDE, aligned};
use crate::signature::Signature;
use crate::{Error, Found, Plan, plan};
use sin_cast::SaturatingFrom;

/// Signatures at least this alike are taken to be one person: the
/// threshold the model's authors give for its cosine similarity.
pub const SAME_PERSON: f32 = 0.363;

/// The face recogniser, ready to run.
pub struct Recognizer {
    plan: Plan,
}

impl Recognizer {
    /// The recogniser from the model file's bytes.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be read.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self { plan: plan(bytes)? })
    }

    /// The signature of a face the detector found in this picture.
    ///
    /// # Errors
    ///
    /// Fails when the model cannot be run on the face.
    pub fn describe(&self, picture: &RgbImage, face: &Found) -> Result<Signature, Error> {
        let square = aligned(picture, &face.marks);
        let outputs = self.plan.run(tvec!(blob(&square)?.into()))?;
        let values = outputs.first().ok_or_else(|| Error("no output".into()))?;
        Signature::new(values.try_as_plain_ram()?.as_slice::<f32>()?)
            .ok_or_else(|| Error("the face model gave no usable signature".into()))
    }
}

/// The square as the model wants it: red, green, blue planes of 0-255.
fn blob(square: &RgbImage) -> Result<Tensor, Error> {
    sin_model::tensor(square, usize::saturating_from(SIDE), |colour| colour.map(f32::from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Detector;

    /// The real model, when `SIN_FACE_MODEL` names its file. CI downloads
    /// it; without it the test has nothing to check.
    fn model() -> Option<Recognizer> {
        let path = std::env::var_os("SIN_FACE_MODEL")?;
        let bytes = std::fs::read(path).expect("SIN_FACE_MODEL names a readable file");
        Some(Recognizer::from_bytes(&bytes).expect("the model loads"))
    }

    /// The signatures of the faces in a test photo, left to right, or `None`
    /// without the photos.
    fn signatures(recognizer: &Recognizer, name: &str) -> Option<Vec<Signature>> {
        let picture = crate::testing::picture(name)?;
        let mut faces = Detector::new().expect("detector").find(&picture).expect("found");
        faces.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        let describe = |face| recognizer.describe(&picture, face).expect("described");
        Some(faces.iter().map(describe).collect())
    }

    #[test]
    fn one_person_matches_across_photos_and_others_do_not() {
        let Some(recognizer) = model() else { return };
        assert!(Recognizer::from_bytes(b"not a model").is_err());
        let faces = |name| signatures(&recognizer, name);
        let (Some(pair), Some(a), Some(b), Some(astronaut)) = (
            faces("pair.jpg"),
            faces("portrait-a.jpg"),
            faces("portrait-b.jpg"),
            faces("astronaut.jpg"),
        ) else {
            return;
        };
        let score = |x: &Signature, y: &Signature| x.similarity(y);
        assert!(score(&a[0], &pair[0]) >= SAME_PERSON && score(&b[0], &pair[1]) >= SAME_PERSON);
        assert!(score(&a[0], &b[0]) < SAME_PERSON && score(&pair[0], &pair[1]) < SAME_PERSON);
        assert!(score(&a[0], &astronaut[0]) < SAME_PERSON);
    }
}
