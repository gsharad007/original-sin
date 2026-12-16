//! Telling people apart with SFace (Apache-2.0 licence): each face becomes
//! a signature, and faces of one person have signatures that point the
//! same way. The model is 39 MB, so it is downloaded once on request.

use image::RgbImage;
use std::fmt::Write as _;
use tract_onnx::prelude::*;

use crate::align::{SIDE, aligned};
use crate::{Error, Found, Plan, plan};
use sin_cast::{NearestFrom, SaturatingFrom};

/// Signatures at least this alike are taken to be one person: the
/// threshold the model's authors give for its cosine similarity.
pub const SAME_PERSON: f32 = 0.363;
/// The numbers in a signature.
const LENGTH: usize = 128;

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
    let side = usize::saturating_from(SIDE);
    let mut planes = vec![0.0_f32; 3 * side * side];
    for (x, y, pixel) in square.enumerate_pixels() {
        let at = usize::saturating_from(y) * side + usize::saturating_from(x);
        for (slot, value) in planes.iter_mut().skip(at).step_by(side * side).zip(pixel.0) {
            *slot = f32::from(value);
        }
    }
    Ok(Tensor::from_shape(&[1, 3, side, side], &planes)?)
}

/// What a face looks like, as a direction in 128 dimensions, kept in
/// 128 bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Signature([i8; LENGTH]);

impl Signature {
    /// From the model's numbers; `None` unless there are 128 of them and
    /// they are not all zero.
    #[must_use]
    pub fn new(values: &[f32]) -> Option<Self> {
        let values: &[f32; LENGTH] = values.try_into().ok()?;
        let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        let largest = values.iter().fold(0.0_f32, |most, v| most.max(v.abs())) / length;
        (length.is_finite() && length > f32::EPSILON)
            .then(|| Self(values.map(|v| byte(v / length / largest))))
    }

    /// A made-up signature, the same for the same seed, to try grouping
    /// without the model.
    #[cfg(any(test, feature = "fixture"))]
    #[must_use]
    pub fn made_up(seed: f32) -> Option<Self> {
        let values: Vec<f32> = (0..128_u8).map(|i| (f32::from(i) + seed).sin()).collect();
        Self::new(&values)
    }

    /// How alike two faces look, from -1 to 1.
    #[must_use]
    pub fn similarity(&self, other: &Self) -> f32 {
        let dot: i32 =
            self.0.iter().zip(&other.0).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum();
        let size = |s: &Self| s.0.iter().map(|v| i32::from(*v).pow(2)).sum::<i32>();
        let sizes = f64::from(size(self)) * f64::from(size(other));
        let cosine = f32::nearest_from(f64::from(dot) / sizes.sqrt());
        if sizes > 0.0 { cosine } else { 0.0 }
    }

    /// The signature as text, for saving.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0
            .iter()
            .try_fold(String::with_capacity(2 * LENGTH), |mut hex, value| {
                write!(hex, "{:02x}", value.to_ne_bytes()[0]).map(|()| hex)
            })
            .unwrap_or_default()
    }

    /// The signature written by [`Signature::to_hex`], if `text` is one.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 2 * LENGTH {
            return None;
        }
        let mut values = [0_i8; LENGTH];
        for (value, pair) in values.iter_mut().zip(bytes.as_chunks::<2>().0) {
            let byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
            *value = i8::from_ne_bytes([byte]);
        }
        Some(Self(values))
    }

    /// The direction between several signatures, for a group or a person.
    pub fn mean<'a>(signatures: impl IntoIterator<Item = &'a Self>) -> Option<Self> {
        let mut sum = vec![0.0_f32; LENGTH];
        for signature in signatures {
            for (total, value) in sum.iter_mut().zip(signature.unit()) {
                *total += value;
            }
        }
        Self::new(&sum)
    }

    /// The signature as numbers of length one together.
    pub(crate) fn unit(&self) -> Vec<f32> {
        let size = self.0.iter().map(|v| f32::from(*v).powi(2)).sum::<f32>().sqrt().max(1.0);
        self.0.iter().map(|v| f32::from(*v) / size).collect()
    }
}

fn byte(unit: f32) -> i8 {
    i8::saturating_from((unit * 127.0).round().clamp(-127.0, 127.0))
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

    /// The signatures of the faces in a test picture, left to right.
    fn signatures(recognizer: &Recognizer, name: &str) -> Vec<Signature> {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let picture = image::open(path).expect("fixture").to_rgb8();
        let mut faces = Detector::new().expect("detector").find(&picture).expect("found");
        faces.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        faces.iter().map(|face| recognizer.describe(&picture, face).expect("described")).collect()
    }

    #[test]
    fn one_person_matches_across_photos_and_others_do_not() {
        let Some(recognizer) = model() else { return };
        let pair = signatures(&recognizer, "pair.jpg");
        let (a, b) =
            (signatures(&recognizer, "portrait-a.jpg"), signatures(&recognizer, "portrait-b.jpg"));
        let astronaut = signatures(&recognizer, "astronaut.jpg");
        let score = |x: &Signature, y: &Signature| x.similarity(y);
        assert!(score(&a[0], &pair[0]) >= SAME_PERSON && score(&b[0], &pair[1]) >= SAME_PERSON);
        assert!(score(&a[0], &b[0]) < SAME_PERSON && score(&pair[0], &pair[1]) < SAME_PERSON);
        assert!(score(&a[0], &astronaut[0]) < SAME_PERSON);
        assert!(Recognizer::from_bytes(b"not a model").is_err());
    }

    #[test]
    fn signatures_compare_by_direction_and_round_trip_as_text() {
        let a = Signature::new(&[1.0; LENGTH]).expect("a");
        let doubled = Signature::new(&[2.0; LENGTH]).expect("doubled");
        assert!((a.similarity(&doubled) - 1.0).abs() < 1e-3, "length does not matter");
        let mut half = [1.0; LENGTH];
        half[..64].fill(-1.0);
        let b = Signature::new(&half).expect("b");
        assert!(a.similarity(&b).abs() < 1e-3, "at right angles");
        assert_eq!(Signature::from_hex(&b.to_hex()), Some(b.clone()));
        assert!(Signature::from_hex("zz").is_none());
        assert!(Signature::from_hex(&"zz".repeat(LENGTH)).is_none());
        assert!(Signature::new(&[0.0; LENGTH]).is_none() && Signature::new(&[1.0; 3]).is_none());
        let middle = Signature::mean([&a, &b]).expect("mean");
        assert!(middle.similarity(&a) > 0.6 && middle.similarity(&b) > 0.6);
        assert!(Signature::mean([]).is_none());
        let empty = Signature([0; LENGTH]);
        assert!(empty.similarity(&a).abs() < f32::EPSILON);
    }
}
