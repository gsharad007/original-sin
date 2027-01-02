//! Red and blue on an X-Trans sensor, for many pixels of a row at once.

use std::iter::repeat;

use super::{ACROSS, EDGE, LANES};

/// Some places of a [`Line`](super::Line), two more at either end than are worked on.
pub(super) type Block = [[f32; LANES + 4]; 4];

/// What [`Filling::apart`](super::Filling::apart) adds up for one colour at each of the pixels.
#[derive(Clone, Copy)]
struct Sums {
    sum: [f32; LANES],
    total: [f32; LANES],
}

/// The three colours of the pixels in the middle of the third of five
/// lines, each as [`Filling::pixel`](super::Filling::pixel) gives it.
pub(super) fn lanes(
    lines: &[Block; ACROSS],
    nearness: &[[f32; ACROSS]; ACROSS],
) -> [[f32; LANES]; 3] {
    let [light, green, sees @ ..] = lines[2].each_ref().map(|values| shifted(values, 2));
    let mut sums = [Sums { sum: [0.0; LANES], total: [0.0; LANES] }; 2];
    let near =
        lines.iter().zip(nearness).flat_map(|(line, near)| (0..).zip(near).zip(repeat(line)));
    near.for_each(|((dx, near), line)| {
        let there = line.each_ref().map(|values| shifted(values, dx));
        added(&mut sums, there, (green, *near));
    });
    let [red, blue] = sums.map(|sums| tinted(green, &sums));
    let [red, blue] = [seen(red, light, sees[0]), seen(blue, light, sees[1])];
    [red, *green, blue].map(|colour| colour.map(|light| light.clamp(0.0, 1.0)))
}

/// A colour with the light itself at the places that see it.
fn seen(mut own: [f32; LANES], light: &[f32; LANES], sees: &[f32; LANES]) -> [f32; LANES] {
    let slots = own.iter_mut().zip(light).zip(sees);
    slots.for_each(|((slot, light), sees)| *slot = if *sees > 0.0 { *light } else { *slot });
    own
}

/// The values from the one `by` places along on.
#[inline]
fn shifted(values: &[f32; LANES + 4], by: usize) -> &[f32; LANES] {
    values.get(by..).and_then(|rest| rest.first_chunk()).unwrap_or(&[0.0; LANES])
}

/// Adds how far red and blue are from green at one place near each pixel,
/// where they are seen there, as
/// [`Filling::apart_at`](super::Filling::apart_at) weighs it.
#[inline]
fn added(
    sums: &mut [Sums; 2],
    [light, green, sees @ ..]: [&[f32; LANES]; 4],
    (own, near): (&[f32; LANES], f32),
) {
    let (mut weights, mut apart) = ([0.0; LANES], [0.0; LANES]);
    let places = weights.iter_mut().zip(&mut apart).zip(light).zip(green).zip(own);
    places.for_each(|((((weight, apart), light), green), own)| {
        *weight = near * EDGE / (EDGE + (green - own).abs());
        *apart = *weight * (light - green);
    });
    for (Sums { sum, total }, sees) in sums.iter_mut().zip(sees) {
        gathered(sum, &apart, sees);
        gathered(total, &weights, sees);
    }
}

/// Adds the values at the places that see a colour.
#[inline]
fn gathered(sum: &mut [f32; LANES], values: &[f32; LANES], sees: &[f32; LANES]) {
    sum.iter_mut().zip(values).zip(sees).for_each(|((sum, value), sees)| *sum += value * sees);
}

/// A colour from green and how far it is from it, as added up.
fn tinted(green: &[f32; LANES], Sums { sum, total }: &Sums) -> [f32; LANES] {
    let mut out = *green;
    for ((slot, sum), total) in out.iter_mut().zip(sum).zip(total) {
        *slot += if *total > 0.0 { sum / total } else { 0.0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_seen_nowhere_near_is_as_green() {
        let (mut sum, mut total) = ([0.0; LANES], [0.0; LANES]);
        (sum[1], total[1]) = (0.5, 2.0);
        let mut expected = [0.5; LANES];
        expected[1] = 0.75;
        assert_eq!(tinted(&[0.5; LANES], &Sums { sum, total }), expected);
    }
}
