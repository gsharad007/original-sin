//! What a face looks like, in numbers that can be compared and kept.

use std::fmt::Write as _;

use sin_cast::{NearestFrom, SaturatingFrom};

/// The numbers in a signature.
const LENGTH: usize = 128;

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
        self.similarity_sized(self.dot(self), (other, other.dot(other)))
    }

    /// [`Self::similarity`], given each one's [`Self::dot`] with itself:
    /// working those out again for each of thousands takes most of the time.
    pub(crate) fn similarity_sized(&self, size: i32, (other, others): (&Self, i32)) -> f32 {
        let sizes = f64::from(size) * f64::from(others);
        let cosine = f32::nearest_from(f64::from(self.dot(other)) / sizes.sqrt());
        if sizes > 0.0 { cosine } else { 0.0 }
    }

    /// The numbers of the two, multiplied each with each and summed.
    pub(crate) fn dot(&self, other: &Self) -> i32 {
        self.0.iter().zip(&other.0).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum()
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
