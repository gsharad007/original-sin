//! Each pixel's missing colours filled in: the filter lets one through at
//! each place, so the other two come from the places around it.

use rayon::prelude::*;

use super::super::filter::Pattern;
use super::super::sensor::{Layout, Sensor};

mod xtrans;

/// A picture in camera colours, three to a pixel, balanced and clipped.
#[derive(Clone, Debug, PartialEq)]
pub(in super::super) struct Planes {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<f32>,
}

/// The sensor's light balanced, clipped where the sensor was full, and
/// with every pixel's three colours: one pixel for each block of the
/// filter when `small`, else each filled in from its neighbours.
pub(in super::super) fn demosaic(sensor: Sensor, balance: [f32; 3], small: bool) -> Planes {
    let Sensor { width, height, layout, mut light } = sensor;
    let Layout::Filtered(pattern) = layout else {
        light.par_chunks_exact_mut(3).for_each(|pixel| balance_in_place(pixel, balance));
        return Planes { width, height, rgb: light };
    };
    let rows = light.par_chunks_mut(width).enumerate();
    rows.for_each(|(y, row)| balance_row(row, balance, |x| pattern.colour(x, y)));
    let mosaic = Mosaic { width, height, pattern, light: &light };
    if small { mosaic.binned() } else { mosaic.interpolated() }
}

fn balance_row(row: &mut [f32], balance: [f32; 3], colour: impl Fn(usize) -> usize) {
    for (x, v) in row.iter_mut().enumerate() {
        *v = (*v * balance.get(colour(x)).copied().unwrap_or(1.0)).min(1.0);
    }
}

fn balance_in_place(pixel: &mut [f32], balance: [f32; 3]) {
    for (v, by) in pixel.iter_mut().zip(balance) {
        *v = (*v * by).min(1.0);
    }
}

/// Balanced sensor light, one colour per pixel.
struct Mosaic<'a> {
    width: usize,
    height: usize,
    pattern: Pattern,
    light: &'a [f32],
}

impl Mosaic<'_> {
    fn colour(&self, x: usize, y: usize) -> usize {
        self.pattern.colour(x, y)
    }

    /// The light at a place, mirrored back in at the edges, which keeps
    /// the filter's pattern.
    fn at(&self, x: isize, y: isize) -> f32 {
        let at = mirrored(y, self.height) * self.width + mirrored(x, self.width);
        self.light.get(at).copied().unwrap_or_default()
    }

    /// The light at a place, or none outside the sensor.
    fn seen(&self, x: isize, y: isize) -> Option<f32> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.width).then(|| self.light.get(y * self.width + x).copied()).flatten()
    }

    /// Each block of the filter as one pixel: its colours averaged.
    fn binned(&self) -> Planes {
        let block = self.pattern.block();
        let (width, height) = (self.width / block, self.height / block);
        let rgb = (0..height * width)
            .into_par_iter()
            .flat_map_iter(|at| self.block((at % width * block, at / width * block), block))
            .collect();
        Planes { width, height, rgb }
    }

    /// The colours of the block of places from `left`, `top`, averaged.
    fn block(&self, (left, top): (usize, usize), across: usize) -> [f32; 3] {
        let places = (0..across * across).map(|at| (left + at % across, top + at / across));
        let read = |(x, y): (usize, usize)| {
            let light = self.light.get(y * self.width + x).copied().unwrap_or_default();
            (self.colour(x, y), light)
        };
        let totals = places.map(read).fold([(0.0_f32, 0.0_f32); 3], added);
        totals.map(|(sum, count)| sum / count.max(1.0))
    }

    /// Every pixel's missing colours filled in from its neighbours.
    fn interpolated(&self) -> Planes {
        let rgb = match self.pattern {
            Pattern::Bayer(_) => self.by_change(),
            Pattern::XTrans(_) => xtrans::filled(self),
        };
        Planes { width: self.width, height: self.height, rgb }
    }

    /// Malvar, He and Cutler's way: each missing colour from the
    /// neighbours of that colour, corrected by how the pixel's own colour
    /// changes there.
    fn by_change(&self) -> Vec<f32> {
        (0..self.height)
            .into_par_iter()
            .flat_map_iter(|y| (0..self.width).flat_map(move |x| self.pixel(x, y)))
            .collect()
    }

    fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let own = self.colour(x, y);
        let (sx, sy) = (x.cast_signed(), y.cast_signed());
        let near = |dx: isize, dy: isize| self.at(sx + dx, sy + dy);
        let mut out = [0.0_f32; 3];
        let mut put = |colour: usize, value: f32| {
            out.get_mut(colour).into_iter().for_each(|slot| *slot = value);
        };
        put(own, near(0, 0));
        if own == 1 {
            put(self.colour(x + 1, y), along(&near, false));
            put(self.colour(x, y + 1), along(&near, true));
        } else {
            put(1, green(&near));
            put(self.colour(x + 1, y + 1), across(&near));
        }
        out.map(|v| v.clamp(0.0, 1.0))
    }
}

/// A place along a side, or as far in from the edge as it is outside.
fn mirrored(at: isize, size: usize) -> usize {
    let last = size.cast_signed() - 1;
    (last - (last - at.abs()).abs()).clamp(0, last).cast_unsigned()
}

/// `totals` of light and count for each colour, with one more reading.
fn added(mut totals: [(f32, f32); 3], (colour, light): (usize, f32)) -> [(f32, f32); 3] {
    if let Some((sum, count)) = totals.get_mut(colour) {
        (*sum, *count) = (*sum + light, *count + 1.0);
    }
    totals
}

/// Green at a red or blue pixel.
fn green(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let sides = near(0, -1) + near(0, 1) + near(-1, 0) + near(1, 0);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(4.0, sides.mul_add(2.0, -far)) / 8.0
}

/// At a green pixel, the colour beside it in its row, or above and below.
fn along(near: &impl Fn(isize, isize) -> f32, upright: bool) -> f32 {
    let near = |dx: isize, dy: isize| if upright { near(dy, dx) } else { near(dx, dy) };
    let beside = near(-1, 0) + near(1, 0);
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let ends = near(-2, 0) + near(2, 0);
    let tops = near(0, -2) + near(0, 2);
    tops.mul_add(0.5, near(0, 0).mul_add(5.0, beside.mul_add(4.0, -corners - ends))) / 8.0
}

/// At a red pixel, blue, or at a blue one, red: from the corners.
fn across(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(6.0, corners.mul_add(2.0, -1.5 * far)) / 8.0
}
