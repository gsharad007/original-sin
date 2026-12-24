//! Where the camera's JPEG lies over the sensor. Lenses bend straight
//! lines, and many cameras straighten them in their JPEG but not in the
//! raw file, so the two agree in the middle and drift apart towards the
//! corners. How much is found by trying: whichever bend makes the JPEG's
//! brightness go best with the sensor's.

use image::RgbImage;
use rayon::prelude::*;

use super::correlation;
use super::patches::{Cell, Patch};
use sin_cast::SaturatingFrom;

/// Steps tried first, in size and in bend, to either side of none.
const SIZES: (i32, f64) = (3, 0.02);
const BENDS: (i32, f64) = (5, 0.03);
/// Rounds of trying half steps around the best.
const ROUNDS: i32 = 4;
/// The JPEG is taken to lie straight over the sensor unless a bend makes
/// the two go together better by this much,
const WORTHWHILE: f64 = 0.002;
/// and when it has fewer patches than this, which are too few to tell.
const FEWEST: usize = 1000;

/// How the JPEG was straightened: a place is moved out from the middle by
/// `size` of how far out it is, and `bend` more in the corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Bend {
    size: f64,
    bend: f64,
}

impl Bend {
    /// The cell as it lies in the JPEG, `wide` by `long`; none when part
    /// of it is outside.
    pub(super) fn moved(self, (column, row): Cell, (wide, long): (u32, u32)) -> Option<Cell> {
        let from_middle = |(from, to): (u32, u32), size: u32| {
            f64::midpoint(f64::from(from), f64::from(to)) - f64::from(size) / 2.0
        };
        let (x, y) = (from_middle(column, wide), from_middle(row, long));
        let corner = f64::from(wide).hypot(f64::from(long)) / 2.0;
        let out = x.mul_add(x, y * y) / (corner * corner).max(1.0);
        let by = self.bend.mul_add(out, self.size);
        Some((shifted(column, x * by, wide)?, shifted(row, y * by, long)?))
    }
}

/// A span moved by the nearest whole number of pixels, if it stays inside.
fn shifted((from, to): (u32, u32), by: f64, size: u32) -> Option<(u32, u32)> {
    let by = i32::saturating_from(by.round());
    Some((from.checked_add_signed(by)?, to.checked_add_signed(by).filter(|&to| to <= size)?))
}

/// The bend that lays the JPEG best over the sensor's patches.
pub(super) fn found(patches: &[Patch], cells: &[Cell], look: &RgbImage) -> Bend {
    let sums = Sums::of(look);
    let raw: Vec<f64> = patches.iter().map(|patch| patch.raw[1].sqrt()).collect();
    let score = |bend: Bend| (likeness(&raw, cells, (&sums, bend)), bend);
    let flat = score(Bend::default());
    let best = (0..=ROUNDS).fold(flat, |best, round| best_around(best, round, score));
    let worthwhile = cells.len() >= FEWEST && best.0 > flat.0 + WORTHWHILE;
    if worthwhile { best.1 } else { flat.1 }
}

/// The best of the bends tried around the best so far: many in the first
/// round, and in each after it those half as far off as before.
fn best_around<S>(best: (f64, Bend), round: i32, score: S) -> (f64, Bend)
where
    S: Fn(Bend) -> (f64, Bend) + Sync + Send,
{
    let finer = 0.5_f64.powi(round);
    let (sizes, bends) = if round == 0 { (SIZES.0, BENDS.0) } else { (1, 1) };
    let tried = around(best.1, (sizes, SIZES.1 * finer), (bends, BENDS.1 * finer));
    let better = |a: (f64, Bend), b: (f64, Bend)| if b.0 > a.0 { b } else { a };
    tried.into_par_iter().map(score).reduce(|| best, better)
}

/// Bends about `middle`, so many steps of such a size to either side.
fn around(middle: Bend, (sizes, size): (i32, f64), (bends, bend): (i32, f64)) -> Vec<Bend> {
    let at = |s: i32, b: i32| Bend {
        size: f64::from(s).mul_add(size, middle.size),
        bend: f64::from(b).mul_add(bend, middle.bend),
    };
    (-sizes..=sizes).flat_map(|s| (-bends..=bends).map(move |b| at(s, b))).collect()
}

/// How closely the JPEG's brightness goes with the sensor's, bent so;
/// not at all when half of the patches fall outside it.
fn likeness(sensor: &[f64], cells: &[Cell], (look, bend): (&Sums, Bend)) -> f64 {
    let pairs: Vec<(f64, f64)> = sensor
        .iter()
        .zip(cells)
        .filter_map(|(&light, cell)| Some((light, look.mean(bend.moved(*cell, look.size)?))))
        .collect();
    if pairs.len() * 2 < cells.len() { -1.0 } else { correlation(&pairs) }
}

/// The JPEG's green added up from its top left corner to each pixel, from
/// which any part's mean is quickly had.
struct Sums {
    size: (u32, u32),
    table: Vec<u32>,
}

impl Sums {
    fn of(look: &RgbImage) -> Self {
        let mut above = vec![0_u32; usize::saturating_from(look.width()) + 1];
        let mut table = above.clone();
        for row in look.rows() {
            add_row(&mut above, row.map(|pixel| u32::from(pixel[1])));
            table.extend(&above);
        }
        Self { size: look.dimensions(), table }
    }

    fn mean(&self, ((left, right), (top, bottom)): Cell) -> f64 {
        let at = |x: u32, y: u32| {
            let place = usize::saturating_from(y) * (usize::saturating_from(self.size.0) + 1);
            let sum = self.table.get(place + usize::saturating_from(x));
            f64::from(sum.copied().unwrap_or_default())
        };
        let sum = at(right, bottom) - at(left, bottom) - at(right, top) + at(left, top);
        sum / f64::from((right - left) * (bottom - top)).max(1.0)
    }
}

/// Adds a row to the sums above it, each of all to the left of a place.
fn add_row(above: &mut [u32], row: impl Iterator<Item = u32>) {
    let mut sum = 0;
    for (slot, value) in above.iter_mut().skip(1).zip(row) {
        sum += value;
        *slot += sum;
    }
}

#[cfg(test)]
mod tests;
