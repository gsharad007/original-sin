//! Blocks of eight by eight pixels as one, two by two, or four by four, from
//! the slowest of the frequencies each is kept as.

use std::num::Wrapping;
use std::ops::{Add, Sub};

use sin_cast::SaturatingFrom;

use super::blocks::Slowest;

/// A block as four by four pixels (Dugad and Ahuja, 2001).
pub(super) fn sixteen(found: &Slowest) -> [[u8; 4]; 4] {
    down(found).map(|row| {
        let (middles, ends) = halves(row);
        let middles = middles.map(|value| (value << 12) + Wrapping((1 << 16) + (128 << 17)));
        together(middles, ends).map(|value| level(value.0 >> 17))
    })
}

/// The columns of frequencies as columns of light, in quarters.
#[inline]
fn down(found: &Slowest) -> [[Wrapping<i32>; 4]; 4] {
    let mut rows = found.map(Wrapping).as_chunks().0.first_chunk().copied().unwrap_or_default();
    let [one, two, three, four] = &mut rows;
    for (((one, two), three), four) in one.iter_mut().zip(two).zip(three).zip(four) {
        let (middles, ends) = halves([*one, *two, *three, *four]);
        let ends = ends.map(|value| (value + Wrapping(512)) >> 10);
        [*one, *two, *three, *four] = together(middles.map(|value| value << 2), ends);
    }
    rows
}

/// Four pixels from what [`halves`] gives.
#[inline]
fn together<T: Copy + Add<Output = T> + Sub<Output = T>>(
    [even, odd]: [T; 2],
    [near, far]: [T; 2],
) -> [T; 4] {
    [even + far, odd + near, odd - near, even - far]
}

/// What the even frequencies of four add up to and differ by, and what the
/// odd ones add near the middle and at the ends, in 4096ths.
fn halves([one, two, three, four]: [Wrapping<i32>; 4]) -> ([Wrapping<i32>; 2], [Wrapping<i32>; 2]) {
    let both = (two + four) * Wrapping(2217);
    let odd = [both + four * Wrapping(-7567), both + two * Wrapping(3135)];
    ([one + three, one - three], odd)
}

/// A block as two by two pixels.
pub(super) fn four(found: &Slowest) -> [[u8; 2]; 2] {
    let [flat, across, _, _, down, both, ..] = found.map(Wrapping);
    let middle = flat + Wrapping(4 + (128 << 3));
    let rows = [(middle + down, across + both), (middle - down, across - both)];
    rows.map(|(even, odd)| [even + odd, even - odd].map(|value| level(value.0 >> 3)))
}

/// A block as one pixel.
pub(super) fn one(found: &Slowest) -> u8 {
    level((found[0].wrapping_add(128 * 8)) / 8)
}

fn level(value: i32) -> u8 {
    u8::saturating_from(value)
}
