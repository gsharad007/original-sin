//! Blending pictures at every scale of a Laplacian pyramid (Burt and
//! Adelson, 1983).
//!
//! Each picture's detail is blended by its weights blurred to that scale,
//! so fine detail changes over at once and broad light gently, and where
//! one picture gives way to another does not show.

use image::Rgb;
use rayon::prelude::*;

use sin_cast::SaturatingFrom;
use sin_output::made::Deep;

/// A pyramid stops once its shorter side is no longer than this.
const SMALLEST: u32 = 8;
/// The most scales in a pyramid.
const MOST_SCALES: usize = 16;
/// The blur of a pyramid, as weights of the samples two before to two after.
const BLUR: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

/// One channel of a picture, or its weights.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plane {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) values: Vec<f32>,
}

/// The blend so far: at each scale, the weighed sum of each channel's
/// detail, and the sum of the weights.
pub(crate) struct Blend {
    width: u32,
    height: u32,
    sums: [Vec<Plane>; 3],
    weights: Vec<Plane>,
}

impl Blend {
    /// A blend of `scales` scales, each half the size of the one before.
    pub(crate) fn new(width: u32, height: u32, scales: usize) -> Self {
        let mut sizes = vec![(width, height)];
        while sizes.len() < scales.max(1) {
            let Some(&(width, height)) = sizes.last() else { break };
            sizes.push((width.div_ceil(2), height.div_ceil(2)));
        }
        let blank: Vec<Plane> =
            sizes.iter().map(|&(width, height)| Plane::zero(width, height)).collect();
        Self { width, height, sums: [blank.clone(), blank.clone(), blank.clone()], weights: blank }
    }

    pub(crate) const fn scales(&self) -> usize {
        self.weights.len()
    }

    pub(crate) const fn width(&self) -> u32 {
        self.width
    }

    pub(crate) const fn height(&self) -> u32 {
        self.height
    }

    /// Adds a picture's channels, weighed pixel by pixel, with its top left
    /// corner at `corner`. The corner must be a multiple of the size of the
    /// coarsest scale's pixels, so that it falls on a pixel at every scale.
    pub(crate) fn add(&mut self, channels: [Plane; 3], weight: Plane, corner: (u32, u32)) {
        let weights = gaussian(weight, self.scales());
        for (sums, channel) in self.sums.iter_mut().zip(channels) {
            let details = laplacian(channel, weights.len());
            for (scale, ((sum, detail), weight)) in
                sums.iter_mut().zip(details).zip(&weights).enumerate()
            {
                sum.add_at(shrunk(corner, scale), &detail, Some(weight));
            }
        }
        for (scale, (total, weight)) in self.weights.iter_mut().zip(&weights).enumerate() {
            total.add_at(shrunk(corner, scale), weight, None);
        }
    }

    /// The blended picture.
    pub(crate) fn finish(self) -> Deep {
        let weights = self.weights;
        let channels = self.sums.map(|sums| {
            collapse(
                sums.into_iter().zip(&weights).map(|(sum, weight)| sum.divided(weight)).collect(),
            )
        });
        Deep::from_fn(self.width, self.height, |x, y| {
            let at =
                usize::try_from(u64::from(y) * u64::from(self.width) + u64::from(x)).unwrap_or(0);
            Rgb(channels
                .each_ref()
                .map(|channel| sample(channel.values.get(at).copied().unwrap_or_default())))
        })
    }
}

/// `corner` at the given scale.
fn shrunk((x, y): (u32, u32), scale: usize) -> (u32, u32) {
    let scale = u32::try_from(scale).unwrap_or(31).min(31);
    (x >> scale, y >> scale)
}

/// How many scales a pyramid of a picture this size has: halving until
/// the shorter side is no longer than [`SMALLEST`].
pub(crate) fn depth(mut width: u32, mut height: u32) -> usize {
    let mut scales = 1;
    while width.min(height) > SMALLEST && scales < MOST_SCALES {
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
        scales += 1;
    }
    scales
}

/// The picture's three channels, from 0 to 1, in the window at `corner`.
pub(crate) fn channels(
    picture: &Deep,
    (x, y): (u32, u32),
    (width, height): (u32, u32),
) -> [Plane; 3] {
    let mut planes = [0; 3].map(|_| Plane::zero(width, height));
    let row = usize::try_from(width).unwrap_or(0);
    for (channel, plane) in planes.iter_mut().enumerate() {
        plane.values.par_chunks_mut(row.max(1)).enumerate().for_each(|(down, line)| {
            let down = u32::try_from(down).unwrap_or(0);
            for (across, value) in (0..).zip(line.iter_mut()) {
                let pixel = picture.get_pixel(x + across, y + down);
                let level = pixel.0.get(channel).copied().unwrap_or_default();
                *value = f32::from(level) / f32::from(u16::MAX);
            }
        });
    }
    planes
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
    let mut details: Vec<Plane> = (gaussian.iter().zip(gaussian.iter().skip(1)))
        .map(|(fine, coarse)| fine.less(&coarse.expanded(fine.width, fine.height)))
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
pub(crate) fn sample(value: f32) -> u16 {
    u16::saturating_from((value.clamp(0.0, 1.0) * f32::from(u16::MAX)).round())
}

impl Plane {
    pub(crate) fn zero(width: u32, height: u32) -> Self {
        Self::filled(width, height, 0.0)
    }

    pub(crate) fn filled(width: u32, height: u32, value: f32) -> Self {
        let length = usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(0);
        Self { width, height, values: vec![value; length] }
    }

    fn row(&self) -> usize {
        usize::try_from(self.width).unwrap_or(0).max(1)
    }

    /// The value at `(x, y)`, the edge's beyond the plane.
    pub(crate) fn at(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, i64::from(self.width) - 1);
        let y = y.clamp(0, i64::from(self.height) - 1);
        let at = usize::try_from(y * i64::from(self.width) + x).unwrap_or(0);
        self.values.get(at).copied().unwrap_or_default()
    }

    /// The column and row of the value at `at`.
    pub(crate) fn place(&self, at: usize) -> (i64, i64) {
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

    pub(crate) fn from_fn(width: u32, height: u32, value: impl Fn(i64, i64) -> f32 + Sync) -> Self {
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

    /// Adds each value, times its weight if there are weights, the planes'
    /// top left corner at `corner` of this one; what falls outside is left
    /// out.
    fn add_at(&mut self, (x, y): (u32, u32), values: &Self, weights: Option<&Self>) {
        let row = self.row();
        let left = usize::try_from(x).unwrap_or(usize::MAX);
        let lines = self.values.par_chunks_mut(row).skip(usize::try_from(y).unwrap_or(usize::MAX));
        lines.zip(values.values.par_chunks(values.row())).enumerate().for_each(
            |(down, (line, values))| {
                let Some(line) = line.get_mut(left..) else { return };
                let weights =
                    weights.and_then(|weights| weights.values.chunks(weights.row()).nth(down));
                for (at, (sum, value)) in line.iter_mut().zip(values).enumerate() {
                    let weight = |weights: &[f32]| weights.get(at).copied().unwrap_or_default();
                    *sum += weights.map_or(*value, |weights| value * weight(weights));
                }
            },
        );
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
