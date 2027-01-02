//! Exposure fusion: each photo weighed, pixel by pixel, by its contrast,
//! its saturation and how near mid-grey it is, and the photos blended at
//! every scale of a Laplacian pyramid, so that where one gives way to
//! another does not show.

use rayon::prelude::*;

use crate::pyramid::{self, Plane};
use sin_output::made::Deep;

/// How far from mid-grey a sample may be and still count as well exposed.
const SPREAD: f32 = 0.2;
/// Added to contrast and to saturation, so that a flat or grey part is
/// still weighed by its exposure rather than by nothing.
const FLOOR: f32 = 0.01;

/// The photos fused so far.
pub(super) struct Blend(pyramid::Blend);

impl Blend {
    pub(super) fn new(width: u32, height: u32) -> Self {
        Self(pyramid::Blend::new(width, height, pyramid::depth(width, height)))
    }

    /// Adds the part of `picture` at `corner` the blend's size.
    pub(super) fn add(&mut self, picture: &Deep, corner: (u32, u32)) {
        let size = (self.0.width(), self.0.height());
        let channels = pyramid::channels(picture, corner, size);
        let weights = weigh(&channels);
        self.0.add(channels, weights, (0, 0));
    }

    /// The fused picture.
    pub(super) fn finish(self) -> Deep {
        self.0.finish()
    }
}

/// Each pixel's weight: its contrast, its saturation and how well exposed
/// it is, multiplied.
fn weigh([red, green, blue]: &[Plane; 3]) -> Plane {
    let grey = Plane {
        values: (red.values.par_iter().zip(&green.values).zip(&blue.values))
            .map(|((r, g), b)| (r + g + b) / 3.0)
            .collect(),
        ..red.clone()
    };
    let contrast = contrast(&grey);
    let values = (red.values.par_iter().zip(&green.values).zip(&blue.values))
        .zip(&contrast.values)
        .map(|(((&red, &green), &blue), &contrast)| {
            let rgb = [red, green, blue];
            (contrast + FLOOR) * (saturation(rgb) + FLOOR) * exposed(rgb)
        })
        .collect();
    Plane { values, ..grey }
}

/// How far the channels spread from their mean.
fn saturation(rgb: [f32; 3]) -> f32 {
    let mean = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
    (rgb.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / 3.0).sqrt()
}

/// How near mid-grey every channel is.
fn exposed(rgb: [f32; 3]) -> f32 {
    let off: f32 = rgb.iter().map(|value| (value - 0.5).powi(2)).sum();
    (-off / (2.0 * SPREAD * SPREAD)).exp()
}

/// How much each value differs from the four beside it.
fn contrast(plane: &Plane) -> Plane {
    Plane::by_lines((plane.width, plane.height), |y, out| {
        let y = y.cast_signed();
        let [above, line, below] = [y - 1, y, y + 1].map(|y| plane.line(y));
        let (first, last) = (line.first().copied(), line.last().copied());
        let before = first.into_iter().chain(line.iter().copied());
        let after = line.iter().skip(1).copied().chain(last);
        let beside = before.zip(after).zip(above.iter().zip(below));
        let values = out.iter_mut().zip(line).zip(beside);
        for ((slot, value), ((before, after), (above, below))) in values {
            *slot = 4.0_f32.mul_add(-value, before + after + above + below).abs();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_is_how_far_a_pixel_is_from_those_around_it() {
        let shades = (0_u8..35).map(|at| f32::from(at.wrapping_mul(97) % 41) / 41.0);
        let plane = Plane { width: 7, height: 5, values: shades.collect() };
        let found = contrast(&plane);
        for (at, found) in found.values.iter().enumerate() {
            let (x, y) = plane.place(at);
            let beside = plane.at(x - 1, y) + plane.at(x + 1, y);
            let around = beside + plane.at(x, y - 1) + plane.at(x, y + 1);
            let expected = 4.0_f32.mul_add(-plane.at(x, y), around).abs();
            assert!((found - expected).abs() < 1e-6, "{found}, not {expected}, at {x} {y}");
        }
    }
}
