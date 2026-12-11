//! Exposure fusion: each photo weighed, pixel by pixel, by its contrast,
//! its saturation and how near mid-grey it is, and the photos blended at
//! every scale of a Laplacian pyramid, so that where one gives way to
//! another does not show.

use image::Rgb;
use rayon::prelude::*;

use crate::made::Deep;

/// How far from mid-grey a sample may be and still count as well exposed.
const SPREAD: f32 = 0.2;
/// Added to contrast and to saturation, so that a flat or grey part is
/// still weighed by its exposure rather than by nothing.
const FLOOR: f32 = 0.01;
/// The pyramid stops once its shorter side is no longer than this.
const SMALLEST: u32 = 8;
/// The most scales in a pyramid.
const MOST_SCALES: usize = 16;

/// One channel of a picture, or its weights.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plane {
    width: u32,
    height: u32,
    values: Vec<f32>,
}

/// The blend so far: at each scale, the weighed sum of each channel's
/// detail, and the sum of the weights.
pub(super) struct Blend {
    width: u32,
    height: u32,
    sums: [Vec<Plane>; 3],
    weights: Vec<Plane>,
}

impl Blend {
    pub(super) fn new(width: u32, height: u32) -> Self {
        let scales = blank(width, height);
        Self {
            width,
            height,
            sums: [scales.clone(), scales.clone(), scales.clone()],
            weights: scales,
        }
    }

    /// Adds the part of `picture` at `corner` the blend's size.
    pub(super) fn add(&mut self, picture: &Deep, corner: (u32, u32)) {
        let channels = channels(picture, corner, (self.width, self.height));
        let weights = gaussian(weigh(&channels), self.weights.len());
        for (sums, channel) in self.sums.iter_mut().zip(channels) {
            for ((sum, detail), weight) in
                sums.iter_mut().zip(laplacian(channel, weights.len())).zip(&weights)
            {
                sum.add_product(&detail, weight);
            }
        }
        for (total, weight) in self.weights.iter_mut().zip(&weights) {
            total.add(weight);
        }
    }

    /// The blended picture.
    pub(super) fn finish(self) -> Deep {
        let weights = self.weights;
        let channels = self.sums.map(|sums| {
            collapse(
                sums.into_iter().zip(&weights).map(|(sum, weight)| sum.divided(weight)).collect(),
            )
        });
        Deep::from_fn(self.width, self.height, |x, y| {
            let at =
                usize::try_from(u64::from(y) * u64::from(self.width) + u64::from(x)).unwrap_or(0);
            Rgb(channels.each_ref().map(|channel| sample(channel.values[at])))
        })
    }
}

/// A pyramid of noughts for a picture this size, its scales halving until
/// the shorter side is no longer than [`SMALLEST`].
fn blank(mut width: u32, mut height: u32) -> Vec<Plane> {
    let mut scales = vec![Plane::zero(width, height)];
    while width.min(height) > SMALLEST && scales.len() < MOST_SCALES {
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
        scales.push(Plane::zero(width, height));
    }
    scales
}

/// The picture's three channels, from 0 to 1, in the window at `corner`.
fn channels(picture: &Deep, (x, y): (u32, u32), (width, height): (u32, u32)) -> [Plane; 3] {
    let mut planes = [0; 3].map(|_| Plane::zero(width, height));
    let row = usize::try_from(width).unwrap_or(0);
    for (channel, plane) in planes.iter_mut().enumerate() {
        plane.values.par_chunks_mut(row.max(1)).enumerate().for_each(|(down, line)| {
            let down = u32::try_from(down).unwrap_or(0);
            for (across, value) in (0..).zip(line.iter_mut()) {
                let pixel = picture.get_pixel(x + across, y + down);
                *value = f32::from(pixel.0[channel]) / f32::from(u16::MAX);
            }
        });
    }
    planes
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
    let contrast = grey.contrast();
    let values = (0..red.values.len())
        .into_par_iter()
        .map(|at| {
            let rgb = [red.values[at], green.values[at], blue.values[at]];
            (contrast.values[at] + FLOOR) * (saturation(rgb) + FLOOR) * exposed(rgb)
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

/// The plane and each smaller scale of it, blurred and halved.
fn gaussian(plane: Plane, scales: usize) -> Vec<Plane> {
    let mut pyramid = vec![plane];
    while pyramid.len() < scales {
        let smaller = pyramid.last().map(Plane::reduced);
        pyramid.extend(smaller);
    }
    pyramid
}

/// The plane's detail at each scale, and what is left at the smallest.
fn laplacian(plane: Plane, scales: usize) -> Vec<Plane> {
    let gaussian = gaussian(plane, scales);
    let mut details: Vec<Plane> = gaussian
        .windows(2)
        .map(|pair| pair[0].less(&pair[1].expanded(pair[0].width, pair[0].height)))
        .collect();
    details.extend(gaussian.last().cloned());
    details
}

/// The plane a Laplacian pyramid was made from.
fn collapse(mut details: Vec<Plane>) -> Plane {
    let mut plane = details.pop().unwrap_or_else(|| Plane::zero(1, 1));
    while let Some(detail) = details.pop() {
        plane = detail.plus(&plane.expanded(detail.width, detail.height));
    }
    plane
}

/// A 16-bit sample of a value from 0 to 1.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=65535 first"
)]
fn sample(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16
}

/// The blur of a pyramid, as weights of the samples two before to two after.
const BLUR: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

impl Plane {
    fn zero(width: u32, height: u32) -> Self {
        Self::filled(width, height, 0.0)
    }

    fn filled(width: u32, height: u32, value: f32) -> Self {
        let length = usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(0);
        Self { width, height, values: vec![value; length] }
    }

    fn row(&self) -> usize {
        usize::try_from(self.width).unwrap_or(0).max(1)
    }

    /// The value at `(x, y)`, the edge's beyond the plane.
    fn at(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, i64::from(self.width) - 1);
        let y = y.clamp(0, i64::from(self.height) - 1);
        let at = usize::try_from(y * i64::from(self.width) + x).unwrap_or(0);
        self.values[at]
    }

    /// How much each value differs from the four beside it.
    fn contrast(&self) -> Self {
        let values = (0..self.values.len())
            .into_par_iter()
            .map(|at| {
                let (x, y) = self.place(at);
                let around =
                    self.at(x - 1, y) + self.at(x + 1, y) + self.at(x, y - 1) + self.at(x, y + 1);
                4.0_f32.mul_add(-self.at(x, y), around).abs()
            })
            .collect();
        Self { values, ..self.clone() }
    }

    fn place(&self, at: usize) -> (i64, i64) {
        let row = self.row();
        (i64::try_from(at % row).unwrap_or(0), i64::try_from(at / row).unwrap_or(0))
    }

    /// Blurred and halved.
    fn reduced(&self) -> Self {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let across = Self::from_fn(width, self.height, |x, y| {
            BLUR.iter().zip(-2..).map(|(weight, step)| weight * self.at(2 * x + step, y)).sum()
        });
        Self::from_fn(width, height, |x, y| {
            BLUR.iter().zip(-2..).map(|(weight, step)| weight * across.at(x, 2 * y + step)).sum()
        })
    }

    /// Doubled to `width` by `height` and blurred, as a pyramid expands.
    fn expanded(&self, width: u32, height: u32) -> Self {
        let across = Self::from_fn(width, self.height, |x, y| between(x, |at| self.at(at, y)));
        Self::from_fn(width, height, |x, y| between(y, |at| across.at(x, at)))
    }

    fn from_fn(width: u32, height: u32, value: impl Fn(i64, i64) -> f32 + Sync) -> Self {
        let mut plane = Self::zero(width, height);
        let row = plane.row();
        plane.values.par_chunks_mut(row).enumerate().for_each(|(y, line)| {
            let y = i64::try_from(y).unwrap_or(0);
            for (x, slot) in (0..).zip(line.iter_mut()) {
                *slot = value(x, y);
            }
        });
        plane
    }

    fn zip_with(&self, other: &Self, op: impl Fn(f32, f32) -> f32 + Sync) -> Self {
        let values = self.values.par_iter().zip(&other.values).map(|(&a, &b)| op(a, b)).collect();
        Self { values, ..self.clone() }
    }

    fn less(&self, other: &Self) -> Self {
        self.zip_with(other, |a, b| a - b)
    }

    fn plus(&self, other: &Self) -> Self {
        self.zip_with(other, |a, b| a + b)
    }

    /// Each value over the weight there, or nought where nothing weighs.
    fn divided(&self, weights: &Self) -> Self {
        self.zip_with(weights, |value, weight| if weight > 0.0 { value / weight } else { 0.0 })
    }

    fn add(&mut self, other: &Self) {
        self.values.par_iter_mut().zip(&other.values).for_each(|(sum, value)| *sum += value);
    }

    fn add_product(&mut self, values: &Self, weights: &Self) {
        let products = values.values.par_iter().zip(&weights.values);
        self.values
            .par_iter_mut()
            .zip(products)
            .for_each(|(sum, (value, weight))| *sum += value * weight);
    }
}

/// The value at `at` on a line twice as long as the one `value` reads.
fn between(at: i64, value: impl Fn(i64) -> f32) -> f32 {
    let half = at.div_euclid(2);
    if at % 2 == 0 {
        6.0_f32.mul_add(value(half), value(half - 1) + value(half + 1)) / 8.0
    } else {
        f32::midpoint(value(half), value(half + 1))
    }
}
