//! Where the part of the sensor that saw light ends on the right, for
//! files that do not say. Past it lie covered columns, which read much the
//! same from top to bottom, or columns that only repeat those before them.

use super::super::sensor::Readings;
use sin_cast::NearestFrom;

/// No more than one column in so many is ever cut.
const MOST: usize = 30;
/// A covered column's readings stray less than this part of what those of
/// the columns further in do.
const STILL: f64 = 0.2;

/// The readings without the columns on the right that saw no light.
pub(super) fn trimmed(readings: Readings) -> Option<Readings> {
    let (width, height) = (readings.width, readings.height);
    let most = width / MOST;
    let usual = strays(&readings, width - most - 1).min(strays(&readings, width - most - 2));
    let blind = |x: usize| repeats(&readings, x) || strays(&readings, x) < usual * STILL;
    let last = (width - most..width).find(|&x| (x..width).step_by(2).all(blind));
    let cut = last.map_or(0, |x| (width - x).next_multiple_of(2));
    readings.cropped((0, 0), (width - cut, height))
}

/// A column's readings, from the top.
fn column(readings: &Readings, x: usize) -> impl Iterator<Item = u16> {
    readings.samples.iter().skip(x).step_by(readings.width).copied()
}

/// Whether a column is the same as the last of its colours.
fn repeats(readings: &Readings, x: usize) -> bool {
    x >= 2 && column(readings, x).eq(column(readings, x - 2))
}

/// How far a column's readings stray from their mean, on average.
fn strays(readings: &Readings, x: usize) -> f64 {
    let rows = f64::nearest_from(readings.height.max(1));
    let mean = column(readings, x).map(f64::from).sum::<f64>() / rows;
    column(readings, x).map(|value| (f64::from(value) - mean).abs()).sum::<f64>() / rows
}

#[cfg(test)]
mod tests;
