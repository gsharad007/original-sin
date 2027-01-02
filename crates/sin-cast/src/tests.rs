use proptest::prelude::*;

use super::{
    NearestFrom, SaturatingFrom, nearest_byte, nearest_short, nearest_whole, parted, pixel_count,
};

#[test]
fn floats_past_the_ends_give_the_ends_and_nan_gives_zero() {
    assert_eq!(u8::saturating_from(300.0_f32), u8::MAX, "above the top");
    assert_eq!(u8::saturating_from(-3.0_f64), 0, "below the bottom");
    assert_eq!(i16::saturating_from(f64::NEG_INFINITY), i16::MIN, "minus infinity");
    assert_eq!(u32::saturating_from(f32::NAN), 0, "not a number");
    assert_eq!(i32::saturating_from(-2.9_f64), -2, "toward zero");
}

#[test]
fn integers_past_the_ends_give_the_ends() {
    assert_eq!(u8::saturating_from(-1_i32), 0, "below the bottom");
    assert_eq!(u8::saturating_from(256_u32), u8::MAX, "above the top");
    assert_eq!(i8::saturating_from(-200_i64), i8::MIN, "below a signed bottom");
    assert_eq!(usize::saturating_from(7_u32), 7, "in range");
    assert_eq!(u32::saturating_from(i64::MAX), u32::MAX, "a wide signed top");
}

#[test]
fn counts_past_the_float_mantissa_round_to_the_nearest() {
    assert!((f32::nearest_from(16_777_217_u32) - 16_777_216.0).abs() < 0.5, "2^24 + 1");
    assert!((f64::nearest_from(u64::MAX) - 2.0_f64.powi(64)).abs() < 1.0, "usize::MAX");
    assert!((f32::nearest_from(0.1_f64) - 0.1_f32).abs() < f32::EPSILON, "a narrowed float");
}

proptest! {
    #[test]
    fn a_float_in_range_keeps_its_whole_part(value in -32_768.0_f64..32_767.0) {
        prop_assert!((f64::from(i16::saturating_from(value)) - value.trunc()).abs() < f64::EPSILON);
    }

    #[test]
    fn the_nearest_whole_number_is_within_a_half(value in -4_000_000.0_f32..4_000_000.0) {
        prop_assert!((f64::from(nearest_whole(value)) - f64::from(value)).abs() <= 0.5);
    }

    #[test]
    fn a_count_below_the_mantissa_is_exact(count in 0_u32..(1 << 24)) {
        prop_assert!((f64::from(f32::nearest_from(count)) - f64::from(count)).abs() < f64::EPSILON);
    }
}

#[test]
fn lengths_become_pixel_counts_of_at_least_one() {
    assert_eq!(pixel_count(2.5), 3, "rounded");
    assert_eq!(pixel_count(0.2), 1, "never none");
    assert_eq!(pixel_count(-7.0), 1, "never less than one");
    assert_eq!(pixel_count(1e12), u32::MAX, "held to the range");
    assert_eq!(pixel_count(f64::NAN), 0, "no length");
}

#[test]
fn numbers_of_one_and_two_bytes_are_the_nearest_and_held_to_their_range() {
    let steps = (-1000..70_000_i32).map(|step| f32::nearest_from(step) / 100.0);
    for value in steps.chain([f32::INFINITY, f32::NEG_INFINITY, f32::NAN]) {
        let expected = (value.clamp(0.0, 255.0) + 0.5, (value * 100.0).clamp(0.0, 65_535.0) + 0.5);
        assert_eq!(nearest_byte(value), u8::saturating_from(expected.0), "{value}");
        assert_eq!(nearest_short(value * 100.0), u16::saturating_from(expected.1), "{value}");
    }
}

#[test]
fn a_number_parts_into_its_whole_and_the_rest() {
    assert_eq!(parted(4095.25), (4095, 0.25));
    assert_eq!(parted(3.0), (3, 0.0));
    assert_eq!(parted(-1.5), (0, -1.5), "nothing below nought");
    assert_eq!(parted(f32::NAN).0, 0);
}
