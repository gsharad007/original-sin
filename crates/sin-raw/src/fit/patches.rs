//! The grid of small patches a fit is made on, each read from the sensor
//! and from the camera's JPEG of the same place.

use image::RgbImage;
use rayon::prelude::*;

use super::super::sensor::Readings;
use super::{Region, align};
use sin_cast::{NearestFrom, SaturatingFrom};

/// Patches across the grid, at most.
const ACROSS: usize = 96;

/// One patch: the sensor's average reading of each colour and its
/// highest reading, and the JPEG's average colour and how much it varies.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Patch {
    pub raw: [f64; 3],
    pub peak: u16,
    pub look: [f64; 3],
    pub spread: f64,
}

/// The grid's patches, each read from the sensor and from the JPEG; those
/// the JPEG does not show are left out.
pub(super) fn patches(readings: &Readings, region: Region, look: &RgbImage) -> Option<Vec<Patch>> {
    let grid = grid(region, look.dimensions())?;
    let rows = (0..grid.1).into_par_iter();
    let rows = rows.flat_map_iter(|row| sensor_row((readings, region), grid, row));
    let (patches, cells): (Vec<Patch>, _) = (rows.collect(), cells(grid, look.dimensions()));
    let bend = align::found(&patches, &cells, look);
    let seen = patches.into_iter().zip(cells).filter_map(|(patch, cell)| {
        let (look, spread) = look_patch(look, bend.moved(cell, look.dimensions())?);
        Some(Patch { look, spread, ..patch })
    });
    Some(seen.collect())
}

/// How many patches across and down the region takes, none if too few.
fn grid(region: Region, (wide, _): (u32, u32)) -> Option<(usize, usize)> {
    let across = ACROSS.min(usize::try_from(wide / 4).ok()?).min(region.width / 4);
    let down = (across * region.height + region.width / 2) / region.width.max(1);
    (across >= 8 && down >= 4).then_some((across, down))
}

/// A cell of the grid over the JPEG: its first and end column, then its
/// first and end row.
pub(super) type Cell = ((u32, u32), (u32, u32));

/// The cells of a grid `across` by `down` over a picture `wide` by `long`
/// pixels, row by row.
fn cells((across, down): (usize, usize), (wide, long): (u32, u32)) -> Vec<Cell> {
    let spans = |count: usize, size: u32| -> Vec<(u32, u32)> {
        let edge =
            |i: usize| u32::try_from(i * usize::saturating_from(size) / count).unwrap_or(size);
        (0..count).map(|i| (edge(i), edge(i + 1))).collect()
    };
    let (columns, rows) = (spans(across, wide), spans(down, long));
    rows.iter().flat_map(|&row| columns.iter().map(move |&column| (column, row))).collect()
}

/// Each colour's sum and count of readings in one patch, and the highest
/// reading of any.
type Sums = ([u64; 3], [u64; 3], u16);

/// One row of patches from the sensor: each colour's average reading
/// and the highest reading of any.
fn sensor_row(
    (readings, region): (&Readings, Region),
    (across, down): (usize, usize),
    row: usize,
) -> Vec<Patch> {
    let mut sums: Vec<Sums> = vec![([0; 3], [0; 3], 0); across];
    let (top, bottom) = (row * region.height / down, (row + 1) * region.height / down);
    for y in region.top + top..region.top + bottom {
        add_line(&mut sums, (readings, region), y);
    }
    sums.into_iter().map(averaged).collect()
}

/// Adds sensor line `y`, across the region, to the sums of the patches it
/// crosses.
fn add_line(sums: &mut [Sums], (readings, region): (&Readings, Region), y: usize) {
    let line = readings.samples.get(y * readings.width..(y + 1) * readings.width);
    let (line, across) = (line.unwrap_or_default(), sums.len());
    let edge = |patch: usize| region.left + (patch * region.width).div_ceil(across);
    for (patch, sums) in sums.iter_mut().enumerate() {
        let places = edge(patch)..edge(patch + 1);
        let values = line.get(places.clone()).unwrap_or_default();
        let colours = places.map(|x| readings.pattern.colour(x, y));
        add(sums, colours.zip(values));
    }
}

/// Adds readings, each of one colour, to a patch.
fn add<'a>((sum, count, peak): &mut Sums, readings: impl Iterator<Item = (usize, &'a u16)>) {
    for (colour, value) in readings {
        *peak = (*peak).max(*value);
        if let (Some(sum), Some(count)) = (sum.get_mut(colour), count.get_mut(colour)) {
            (*sum, *count) = (*sum + u64::from(*value), *count + 1);
        }
    }
}

/// A patch of each colour's average reading, and the highest reading.
fn averaged((sum, count, peak): Sums) -> Patch {
    let mean = |c: usize| {
        sum.get(c).zip(count.get(c)).map_or(0.0, |(&total, &seen)| {
            f64::nearest_from(total) / f64::nearest_from(seen.max(1))
        })
    };
    Patch { raw: std::array::from_fn(mean), peak, ..Patch::default() }
}

/// A patch of the JPEG: its average colour from nought to one, and the
/// spread of its pixels about that.
fn look_patch(look: &RgbImage, ((left, right), (top, bottom)): Cell) -> ([f64; 3], f64) {
    let at = |x: u32, y: u32| look.get_pixel(x, y).0.map(|v| f64::from(v) / 255.0);
    let places = (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y)));
    let pixels: Vec<[f64; 3]> = places.map(|(x, y)| at(x, y)).collect();
    let mean = [0, 1, 2].map(|colour| mean(pixels.iter().filter_map(|pixel| pixel.get(colour))));
    let apart = pixels
        .iter()
        .map(|pixel| pixel.iter().zip(&mean).map(|(v, m)| (v - m).powi(2)).sum::<f64>() / 3.0);
    let apart: Vec<f64> = apart.collect();
    (mean, self::mean(apart.iter()).sqrt())
}

fn mean<'a>(values: impl Iterator<Item = &'a f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0_u32), |(sum, count), v| (sum + v, count + 1));
    sum / f64::from(count.max(1))
}
