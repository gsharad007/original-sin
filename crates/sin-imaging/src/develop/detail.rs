//! Noise reduction, dehazing and clarity. Each smooths with a guided
//! filter (He, Sun and Tang, 2010), which follows the edges of a guide
//! picture and so keeps them: where the guide is flat the input is
//! averaged, and where it changes sharply the input is kept.
//!
//! Where the filter reaches far it is worked out on a smaller copy and
//! only its slopes are spread over the whole picture, which the guide at
//! full size then sharpens (He and Sun, "Fast Guided Filter", 2015).

use sin_cast::{NearestFrom, SaturatingFrom};

use super::tile::Tile;

pub(super) mod clarity;
mod field;
pub(super) mod haze;
pub(super) mod noise;
pub(super) use field::Field;

/// Weights of red, green and blue in brightness.
pub(super) const LUMA: [f32; 3] = [0.299, 0.587, 0.114];
/// The level of full light.
const FULL: f32 = 255.0;

/// The brightness of a colour.
pub(super) fn brightness([red, green, blue]: [f32; 3]) -> f32 {
    LUMA[2].mul_add(blue, LUMA[0].mul_add(red, LUMA[1] * green))
}

/// The brightness of each pixel of a tile.
fn lights(tile: &Tile) -> Vec<f32> {
    let [red, green, blue] = &tile.rgb;
    let colours = red.iter().zip(green).zip(blue);
    colours.map(|((&red, &green), &blue)| brightness([red, green, blue])).collect()
}

/// Squares `radius` from each value of planes `width` across, averaged
/// over.
#[derive(Clone, Copy)]
struct Window {
    width: usize,
    radius: usize,
}

impl Window {
    /// Each value the mean of the window round it, as much of it as lies
    /// on the plane: along the rows, then down the columns.
    // WHY: whole rows are added at each step, many values at once, and no error builds up along them
    fn mean(self, plane: &[f32]) -> Vec<f32> {
        let mut across = plane.to_vec();
        let counts = shares(self.width, self.radius);
        for (out, row) in across.chunks_mut(self.width).zip(plane.chunks(self.width)) {
            (1..=self.radius).for_each(|step| sideways(out, row, step));
            out.iter_mut().zip(&counts).for_each(|(sum, share)| *sum *= share);
        }
        self.mean_down(&across)
    }

    /// The means down the columns only.
    fn mean_down(self, plane: &[f32]) -> Vec<f32> {
        let mut down = vec![0.0; plane.len()];
        let counts = shares(plane.len() / self.width, self.radius);
        for ((y, out), share) in down.chunks_mut(self.width).enumerate().zip(counts) {
            self.rows_near(y, plane).for_each(|row| added(out, row));
            for sum in out {
                *sum *= share;
            }
        }
        down
    }

    /// The rows of a plane within reach of row `y`.
    fn rows_near(self, y: usize, plane: &[f32]) -> impl Iterator<Item = &[f32]> {
        let first = y.saturating_sub(self.radius);
        plane.chunks(self.width).skip(first).take(y + self.radius + 1 - first)
    }

    /// `plane` made ready to filter others, or itself, along its edges.
    fn guide(self, plane: &[f32]) -> Guide<'_> {
        let mean = self.mean(plane);
        let squares = self.mean(&product(plane, plane));
        let varied = |(&mean, &square): (&f32, &f32)| mean.mul_add(-mean, square).max(0.0);
        let variance = mean.iter().zip(&squares).map(varied).collect();
        Guide { window: self, plane, mean, variance }
    }
}

/// Adds to each sum of a row the values `step` to its right and left.
fn sideways(sums: &mut [f32], row: &[f32], step: usize) {
    added(sums, row.get(step..).unwrap_or_default());
    added(sums.get_mut(step..).unwrap_or_default(), row);
}

fn added(sums: &mut [f32], values: &[f32]) {
    sums.iter_mut().zip(values).for_each(|(sum, value)| *sum += value);
}

/// A plane blurred by a Gaussian of `sigma` pixels, near enough: three
/// means over windows as wide as it, one after another.
pub(super) fn gaussian(plane: &[f32], width: usize, sigma: f32) -> Vec<f32> {
    let wide = sigma.mul_add(sigma * 4.0, 1.0).sqrt();
    let window = Window { width, radius: usize::saturating_from((wide / 2.0).max(1.0)) };
    window.mean(&window.mean(&window.mean(plane)))
}

/// Each value the least of those within `radius` of it, along the rows,
/// then down the columns.
fn least_around(plane: &[f32], width: usize, radius: usize) -> Vec<f32> {
    let across: Vec<f32> =
        plane.chunks(width).flat_map(|row| least_along(row, 1, radius)).collect();
    least_along(&across, width, radius)
}

/// Each value the most of those within `radius` of it.
fn most_around(plane: &[f32], width: usize, radius: usize) -> Vec<f32> {
    let turned = |plane: &[f32]| -> Vec<f32> { plane.iter().map(|value| -value).collect() };
    turned(&least_around(&turned(plane), width, radius))
}

/// Each value the least of those up to `radius` steps of `stride` either
/// side of it. The reach of each round of comparing is twice the last's
/// (after van Herk, 1992), so a wide window costs little more than a
/// narrow one.
fn least_along(line: &[f32], stride: usize, radius: usize) -> Vec<f32> {
    let (edge, wide) = (vec![f32::MAX; radius * stride], 2 * radius + 1);
    let further = |least: &[f32], step: usize| -> Vec<f32> {
        let ahead = least.get(step * stride..).unwrap_or_default();
        least.iter().zip(ahead).map(|(one, other)| one.min(*other)).collect()
    };
    let (mut least, mut reach) = ([&edge, line, &edge].concat(), 1);
    while 2 * reach <= wide {
        least = further(&least, reach);
        reach *= 2;
    }
    further(&least, wide - reach)
}

/// One over how many values lie within `radius` of each of `length`.
fn shares(length: usize, radius: usize) -> Vec<f32> {
    let count = |at: usize| (at + radius + 1).min(length) - at.saturating_sub(radius);
    (0..length).map(|at| 1.0 / f32::nearest_from(count(at))).collect()
}

/// Two planes multiplied value by value.
fn product(one: &[f32], other: &[f32]) -> Vec<f32> {
    one.iter().zip(other).map(|(a, b)| a * b).collect()
}

/// The guided filter: a plane averaged over the window round each value as
/// far as the guide is flat there.
struct Guide<'a> {
    window: Window,
    plane: &'a [f32],
    mean: Vec<f32>,
    variance: Vec<f32>,
}

/// How much of the guide, and how much more, makes the filtered plane at
/// each value.
type Lines = [Vec<f32>; 2];

impl Guide<'_> {
    /// How `input` follows the guide. `eps` is the variance of the guide
    /// below which it counts as flat.
    fn lines(&self, input: &[f32], eps: f32) -> Lines {
        let means = self.window.mean(input);
        let products = self.window.mean(&product(self.plane, input));
        let guide = self.mean.iter().zip(&self.variance);
        let slope = |((mean, variance), (input, product)): ((&f32, &f32), (&f32, &f32))| {
            mean.mul_add(-input, *product) / (variance + eps)
        };
        let slopes: Vec<f32> = guide.zip(means.iter().zip(&products)).map(slope).collect();
        self.smoothed(&slopes, &means)
    }

    /// How the guide follows itself, which needs no more means.
    fn own_lines(&self, eps: f32) -> Lines {
        let slope = |variance: &f32| variance / (variance + eps);
        let slopes: Vec<f32> = self.variance.iter().map(slope).collect();
        self.smoothed(&slopes, &self.mean)
    }

    /// Lines of these slopes through the `means` of what is filtered, each
    /// the mean of those round it.
    fn smoothed(&self, slopes: &[f32], means: &[f32]) -> Lines {
        let through = slopes.iter().zip(&self.mean).zip(means);
        let offsets: Vec<f32> =
            through.map(|((slope, guide), mean)| slope.mul_add(-guide, *mean)).collect();
        [self.window.mean(slopes), self.window.mean(&offsets)]
    }
}

#[cfg(test)]
mod tests;
