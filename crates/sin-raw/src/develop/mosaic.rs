//! Each pixel's missing colours filled in: the filter lets one through at
//! each place, so the other two come from the places around it.

use std::iter::StepBy;
use std::ops::Range;

use rayon::prelude::*;

use super::super::filter::Pattern;
use super::super::sensor::{Layout, Sensor};

mod bayer;
mod xtrans;

/// One row of a picture in camera colours, each colour on its own.
pub(in super::super) type Row = [Vec<f32>; 3];

/// Fills in the row this far down.
type Fill = Box<dyn Fn(usize, &mut Row) + Sync>;

/// A picture in camera colours, balanced and clipped, its rows worked out
/// one by one when they are wanted, so that no picture of them is kept.
pub(in super::super) struct Planes {
    pub width: usize,
    pub height: usize,
    /// Fills in the row this far down, which is as long as the picture is
    /// wide.
    pub fill: Fill,
}

/// The sensor's light balanced, clipped where the sensor was full, and
/// with every pixel's three colours: one pixel for each block of the
/// filter when `small`, else each filled in from its neighbours.
pub(in super::super) fn demosaic(sensor: Sensor, balance: [f32; 3], small: bool) -> Planes {
    let Sensor { width, height, layout, mut light } = sensor;
    let Layout::Filtered(pattern) = layout else { return parted((width, height), light, balance) };
    let balances = pattern.spread(balance, width);
    light.par_chunks_mut(width * balances.len()).for_each(|rows| {
        rows.chunks_mut(width).zip(&balances).for_each(|(row, balance)| balance_row(row, balance));
    });
    let mosaic = Mosaic { width, height, pattern, light };
    match pattern {
        _ if small => mosaic.binned(),
        Pattern::Bayer(_) => bayer::filled(mosaic),
        Pattern::XTrans(_) => xtrans::filled(mosaic),
    }
}

/// A picture whose sensor saw all three colours at every place.
fn parted((width, height): (usize, usize), light: Vec<f32>, balance: [f32; 3]) -> Planes {
    let fill = move |y: usize, row: &mut Row| {
        let line = light.chunks(3 * width).nth(y).unwrap_or_default();
        for (colour, (out, by)) in row.iter_mut().zip(balance).enumerate() {
            let light = line.iter().skip(colour).step_by(3);
            out.iter_mut().zip(light).for_each(|(slot, light)| *slot = (light * by).min(1.0));
        }
    };
    Planes { width, height, fill: Box::new(fill) }
}

fn balance_row(row: &mut [f32], balance: &[f32]) {
    row.iter_mut().zip(balance).for_each(|(light, by)| *light = (*light * by).min(1.0));
}

/// Balanced sensor light, one colour per pixel.
struct Mosaic {
    width: usize,
    height: usize,
    pattern: Pattern,
    light: Vec<f32>,
}

/// Pixels worked on together.
const LANES: usize = 16;

/// The pixels of a row that are worked on together, all but two or so at
/// either end, and those worked on one by one.
fn shares(width: usize) -> (StepBy<Range<usize>>, impl Iterator<Item = usize>) {
    let end = 2 + width.saturating_sub(4) / LANES * LANES;
    ((2..end).step_by(LANES), (0..width.min(2)).chain(end..width))
}

/// Puts a pixel's colours in their place along a row.
fn put(row: &mut Row, x: usize, pixel: [f32; 3]) {
    let slots = row.iter_mut().map(|out| out.get_mut(x));
    slots.flatten().zip(pixel).for_each(|(slot, light)| *slot = light);
}

impl Mosaic {
    fn colour(&self, x: usize, y: usize) -> usize {
        self.pattern.colour(x, y)
    }

    /// The light along row `y`.
    fn line(&self, y: usize) -> &[f32] {
        self.light.get(y * self.width..(y + 1) * self.width).unwrap_or_default()
    }

    /// The light at a place, mirrored back in at the edges, which keeps
    /// the filter's pattern.
    fn at(&self, x: isize, y: isize) -> f32 {
        let at = mirrored(y, self.height) * self.width + mirrored(x, self.width);
        self.light.get(at).copied().unwrap_or_default()
    }

    /// Each block of the filter as one pixel: its colours averaged.
    fn binned(self) -> Planes {
        let block = self.pattern.block();
        let (width, height) = (self.width / block, self.height / block);
        let fill = move |y: usize, row: &mut Row| {
            row.iter_mut().enumerate().for_each(|(colour, out)| self.averaged((colour, y), out));
        };
        Planes { width, height, fill: Box::new(fill) }
    }

    /// The light of one colour in each block along a row of them, averaged.
    fn averaged(&self, (colour, row): (usize, usize), out: &mut [f32]) {
        let block = self.pattern.block();
        // WHY: every other block of X-Trans has red and blue the other way round
        for from in 0..2 {
            let places = (0..block * block).map(|at| (at % block, row * block + at / block));
            let seen = places.map(|(x, y)| (from * block + x, y));
            let lines = seen.filter(|&(x, y)| self.colour(x, y) == colour);
            let lines = lines.map(|(x, y)| self.line(y).iter().skip(x).step_by(2 * block));
            average(out.iter_mut().skip(from).step_by(2), lines);
        }
    }
}

/// What `lines` add up to at each slot, over how many they are.
fn average<'a, 'b>(
    slots: impl Iterator<Item = &'a mut f32>,
    lines: impl Iterator<Item = impl Iterator<Item = &'b f32>>,
) {
    let mut lines: Vec<_> = lines.collect();
    let count = f32::from(u8::try_from(lines.len()).unwrap_or(u8::MAX).max(1));
    for slot in slots {
        let sum = lines.iter_mut().filter_map(Iterator::next).fold(0.0, |sum, light| sum + light);
        *slot = sum / count;
    }
}

/// A place along a side, or as far in from the edge as it is outside.
fn mirrored(at: isize, size: usize) -> usize {
    let last = size.cast_signed() - 1;
    (last - (last - at.abs()).abs()).clamp(0, last).cast_unsigned()
}
