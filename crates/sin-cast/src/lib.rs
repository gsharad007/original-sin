//! Conversions between numbers that `From` does not offer, each named for
//! what it does to a value that does not fit. The rest of the workspace
//! converts through these, so `as` is written only here.

#![forbid(unsafe_code)]
#![expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "this crate is the one place numbers are cast, each cast named for what it does"
)]

/// A number turned into an integer that may not hold it.
///
/// A float loses its fraction, a value past either end of the integer's range
/// gives that end, and NaN gives zero. Conversions `From` offers are left to
/// `From`.
pub trait SaturatingFrom<F>: Sized {
    /// The integer nearest zero from `value`, held to the integer's range.
    fn saturating_from(value: F) -> Self;
}

/// A number turned into the float nearest it.
///
/// The float is exact up to 2^24 for `f32` and up to 2^53 for `f64`.
pub trait NearestFrom<N>: Sized {
    /// The float nearest `value`.
    fn nearest_from(value: N) -> Self;
}

macro_rules! saturating {
    ($($to:ty),*) => {$(
        impl SaturatingFrom<f32> for $to {
            #[inline]
            fn saturating_from(value: f32) -> Self {
                value as Self
            }
        }

        impl SaturatingFrom<f64> for $to {
            #[inline]
            fn saturating_from(value: f64) -> Self {
                value as Self
            }
        }
    )*};
}

macro_rules! nearest {
    ($float:ty: $($from:ty),*) => {$(
        impl NearestFrom<$from> for $float {
            #[inline]
            fn nearest_from(value: $from) -> Self {
                value as Self
            }
        }
    )*};
}

macro_rules! clamped {
    ($to:ty: $($from:ty),*) => {$(
        impl SaturatingFrom<$from> for $to {
            #[inline]
            fn saturating_from(value: $from) -> Self {
                Self::try_from(value).unwrap_or_else(|_| {
                    if value > <$from>::default() { Self::MAX } else { Self::MIN }
                })
            }
        }
    )*};
}

saturating!(u8, u16, u32, u64, usize, i8, i16, i32, i64);
clamped!(u8: u16, u32, u64, usize, i8, i16, i32, i64);
clamped!(u16: u32, u64, usize, i8, i16, i32, i64);
clamped!(u32: u64, usize, i8, i16, i32, i64);
clamped!(u64: usize, i8, i16, i32, i64);
clamped!(usize: u32, u64, i8, i16, i32, i64);
clamped!(i8: u8, u16, u32, u64, usize, i16, i32, i64);
clamped!(i16: u16, u32, u64, usize, i32, i64);
clamped!(i32: u32, u64, usize, i64);
clamped!(i64: u64, usize);
nearest!(f32: u32, u64, usize, i32, i64, f64);
nearest!(f64: u64, usize, i64);

/// The whole number nearest `value`, for one between -4,000,000 and
/// 4,000,000; the even one of two as near.
///
/// It is far quicker than [`SaturatingFrom`] over many values, as the
/// compiler can work them out side by side.
// WHY: at this size a float's steps are whole numbers, so adding it rounds, and the number is then in its lowest bits
#[inline]
#[must_use]
pub fn nearest_whole(value: f32) -> i32 {
    let shifted = value + 12_582_912.0;
    i32::from_ne_bytes(shifted.to_ne_bytes()).wrapping_sub(0x4B40_0000)
}

/// The byte nearest `value`, the higher of two as near, held to a byte's
/// range; NaN gives zero. As quick over many values as [`nearest_whole`].
#[inline]
#[must_use]
pub fn nearest_byte(value: f32) -> u8 {
    nearest_up_to(value, 255.0) as u8
}

/// As [`nearest_byte`], for a number of two bytes.
#[inline]
#[must_use]
pub fn nearest_short(value: f32) -> u16 {
    nearest_up_to(value, 65_535.0) as u16
}

#[inline]
fn nearest_up_to(value: f32, most: f32) -> i32 {
    nearest_whole((value.max(0.0).min(most) + 0.5).floor())
}

/// The whole part of `value`, for one up to 4,000,000, and what is left
/// of it. Nought and all of it for one below nought or NaN.
#[inline]
#[must_use]
pub fn parted(value: f32) -> (usize, f32) {
    let whole = value.max(0.0).floor();
    (nearest_whole(whole) as usize, value - whole)
}

/// A length in pixels rounded to a whole count of at least one, held to
/// the range of `u32`; NaN, no length at all, gives zero.
#[must_use]
pub fn pixel_count(length: f64) -> u32 {
    u32::saturating_from(length.round().clamp(1.0, f64::from(u32::MAX)))
}

#[cfg(test)]
mod tests;
