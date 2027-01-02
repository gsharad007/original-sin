//! Corners found in each photo once drawn onto the cylinder, each told by
//! the light around it, and matched between photos.
//!
//! Corners are where light changes both across and down (Harris and
//! Stephens, 1988), and each is described by an 8 x 8 grid of the light
//! around it, made even in brightness and contrast (after Brown, Szeliski
//! and Winder's MOPS, 2005). On the cylinder neighbouring photos differ
//! by little more than a slide, so the grids are not turned or scaled.

use rayon::prelude::*;

use super::lens::Lens;
use crate::merge::align::NEIGHBOURS;
use crate::pyramid::Plane;
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_output::made::Deep;

/// The most corners kept in a photo.
const MOST: usize = 1000;
/// Each square of this side keeps at most its strongest corner, so that
/// corners spread over the photo.
const CELL: i64 = 16;
/// Harris's weight of the trace against the determinant.
const HARRIS: f32 = 0.05;
/// Corners weaker than this share of the strongest are left out.
const WEAKEST: f32 = 0.0005;
/// Samples across each side of a corner's grid.
const SIDE: usize = 8;
/// How far apart the grid's samples are, in pixels.
const SPACING: f64 = 2.5;
/// How far from a corner its grid and blur reach, so that all of it must
/// lie within the photo.
const MARGIN: i64 = 14;
/// The best match must be this much nearer than the second best, as a
/// share of the distance (Lowe's ratio).
const RATIO: f32 = 0.8;
/// A grid of nearly even light describes nothing.
const FLAT: f32 = 1e-4;
/// A corner, where it lies on the cylinder and the light around it.
#[derive(Clone, Debug)]
pub(super) struct Feature {
    pub(super) at: (f64, f64),
    grid: [f32; SIDE * SIDE],
}

/// A photo drawn onto the cylinder, in grey, and where it holds light.
struct Sheet {
    grey: Plane,
    inside: Vec<bool>,
    /// The point on the cylinder at the sheet's top left pixel.
    corner: (f64, f64),
}

/// The photo's corners, strongest first.
pub(super) fn features(picture: &Deep, lens: Lens) -> Vec<Feature> {
    let sheet = sheet(picture, lens);
    let smooth = sheet.grey.blurred();
    let strength = strength(&smooth);
    let usable = usable(&sheet);
    let fine = smooth.blurred();
    corners(&strength, &usable)
        .into_iter()
        .filter_map(|(x, y)| {
            let grid = grid(&fine, (x, y))?;
            Some(Feature { at: (x + sheet.corner.0, y + sheet.corner.1), grid })
        })
        .collect()
}

/// The photo on the cylinder.
fn sheet(picture: &Deep, lens: Lens) -> Sheet {
    let (reach, _) = lens.reach();
    let (width, height) = (whole(2.0 * reach).saturating_add(1), picture.height());
    let corner = (-f64::from(width - 1) / 2.0, -f64::from(height - 1) / 2.0);
    let columns: Vec<_> = (0..width).map(|x| lens.column(f64::from(x) + corner.0)).collect();
    let light = Light::of(picture);
    let mut grey = Plane::zero(width, height);
    let mut inside = vec![false; grey.values.len()];
    let marks = inside.par_chunks_mut(columns.len());
    let rows = grey.values.par_chunks_mut(columns.len()).zip(marks);
    rows.enumerate().for_each(|(y, (row, marks))| {
        let down = f64::nearest_from(y) + corner.1;
        row.iter_mut().zip(marks).zip(&columns).for_each(|((grey, mark), column)| {
            let pixel = lens.on(*column, down);
            *mark = lens.holds(pixel);
            *grey = if *mark { light.at(pixel) } else { 0.0 };
        });
    });
    Sheet { grey, inside, corner }
}

/// A photo's grey, from 0 to 1.
struct Light {
    values: Vec<f64>,
    size: (u32, u32),
}

impl Light {
    fn of(picture: &Deep) -> Self {
        let grey = |rgb: &[u16; 3]| {
            let [red, green, blue] = rgb.map(f64::from);
            0.0722f64.mul_add(blue, 0.2126f64.mul_add(red, 0.7152 * green)) / 65535.0
        };
        let values = picture.as_raw().as_chunks().0.par_iter().map(grey).collect();
        Self { values, size: picture.dimensions() }
    }

    /// The grey at `(x, y)`, between the pixels.
    fn at(&self, (x, y): (f64, f64)) -> f32 {
        let (left, top) = (x.floor(), y.floor());
        let (right, below) = (x - left, y - top);
        let [upper, lower] = [0.0, 1.0].map(|down| {
            let [near, next] = [0.0, 1.0].map(|along| self.value(left + along, top + down));
            (next - near).mul_add(right, near)
        });
        narrow((lower - upper).mul_add(below, upper))
    }

    fn value(&self, x: f64, y: f64) -> f64 {
        let within = |at: f64, side: u32| u32::saturating_from(at).min(side - 1);
        let (column, row) = (within(x, self.size.0), within(y, self.size.1));
        let across = usize::saturating_from(self.size.0);
        let at = usize::saturating_from(row) * across + usize::saturating_from(column);
        self.values.get(at).copied().unwrap_or_default()
    }
}

/// How much like a corner each pixel is: Harris's measure of how the light
/// changes around it.
fn strength(grey: &Plane) -> Plane {
    let xx = products(grey, |across, _| across * across);
    let yy = products(grey, |_, down| down * down);
    let xy = products(grey, |across, down| across * down);
    Plane::by_lines((xx.width, xx.height), |y, out| {
        let y = y.cast_signed();
        let sums = xx.line(y).iter().zip(yy.line(y)).zip(xy.line(y));
        for (slot, ((xx, yy), xy)) in out.iter_mut().zip(sums) {
            *slot = (HARRIS * (xx + yy)).mul_add(-(xx + yy), xx.mul_add(*yy, -xy * xy));
        }
    })
}

/// What `pick` makes of how the light changes across and down at each
/// place, blurred twice.
fn products(grey: &Plane, pick: impl Fn(f32, f32) -> f32 + Sync) -> Plane {
    let size = (grey.width, grey.height);
    Plane::by_lines(size, |y, out| sloped((grey, y), out, &pick)).blurred().blurred()
}

/// What `pick` makes of how the light changes across and down at each
/// place of a line.
fn sloped((grey, y): (&Plane, usize), out: &mut [f32], pick: impl Fn(f32, f32) -> f32) {
    let y = y.cast_signed();
    let [above, line, below] = [y - 1, y, y + 1].map(|y| grey.line(y));
    let before = line.first().into_iter().chain(line);
    let after = line.iter().skip(1).chain(line.last());
    let beside = before.zip(after).zip(above.iter().zip(below));
    for (slot, ((before, after), (above, below))) in out.iter_mut().zip(beside) {
        *slot = pick((after - before) / 2.0, (below - above) / 2.0);
    }
}

/// Which pixels lie at least [`MARGIN`] within the photo's light.
fn usable(sheet: &Sheet) -> Vec<bool> {
    let (width, height) = (i64::from(sheet.grey.width), i64::from(sheet.grey.height));
    let outside = outside_table(sheet);
    let sum = |x: i64, y: i64| {
        let at = usize::try_from(y * (width + 1) + x).ok();
        at.and_then(|at| outside.get(at)).copied().unwrap_or(0)
    };
    (0..sheet.inside.len())
        .map(|at| {
            let (x, y) = sheet.grey.place(at);
            let (left, top, right, bottom) =
                (x - MARGIN, y - MARGIN, x + MARGIN + 1, y + MARGIN + 1);
            left >= 0 && top >= 0 && right <= width && bottom <= height && {
                sum(right, bottom) + sum(left, top) == sum(left, bottom) + sum(right, top)
            }
        })
        .collect()
}

/// A summed-area table of the pixels outside the photo's light, a row and
/// a column bigger than the photo: each place holds how many lie above
/// and left of it.
#[expect(
    clippy::indexing_slicing,
    reason = "a summed-area table one row and column bigger than the photo, as asserted"
)]
fn outside_table(sheet: &Sheet) -> Vec<u32> {
    let row = usize::saturating_from(sheet.grey.width);
    let height = usize::saturating_from(sheet.grey.height);
    let mut outside = vec![0_u32; (row + 1) * (height + 1)];
    debug_assert_eq!(sheet.inside.len(), row * height, "a mark for each pixel");
    for (at, inside) in sheet.inside.iter().enumerate() {
        let (x, y) = (at % row.max(1), at / row.max(1));
        let below = (y + 1) * (row + 1) + x + 1;
        outside[below] = u32::from(!inside) + outside[below - 1] + outside[below - row - 1]
            - outside[below - row - 2];
    }
    outside
}

/// The strongest corner in each cell, where it is a peak, placed between
/// pixels by the curve of the strength around it.
fn corners(strength: &Plane, usable: &[bool]) -> Vec<(f64, f64)> {
    let strongest = (strength.values.iter().zip(usable))
        .filter(|(_, usable)| **usable)
        .map(|(value, _)| *value)
        .fold(0.0_f32, f32::max);
    let (columns, rows) =
        (i64::from(strength.width).div_euclid(CELL), i64::from(strength.height).div_euclid(CELL));
    let mut found: Vec<(f32, (f64, f64))> = (0..rows)
        .into_par_iter()
        .flat_map_iter(|row| (0..columns).map(move |column| (column, row)))
        .filter_map(|cell| peak(strength, usable, cell))
        .filter(|(value, _)| *value > WEAKEST * strongest)
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().take(MOST).map(|(_, at)| at).collect()
}

/// The strongest usable peak in a cell, and where it lies.
fn peak(strength: &Plane, usable: &[bool], (column, row): (i64, i64)) -> Option<(f32, (f64, f64))> {
    let cell = (0..CELL).flat_map(|y| (0..CELL).map(move |x| (column * CELL + x, row * CELL + y)));
    let index = |x: i64, y: i64| usize::try_from(y * i64::from(strength.width) + x).unwrap_or(0);
    let (value, (x, y)) = cell
        .filter(|&(x, y)| usable.get(index(x, y)) == Some(&true))
        .map(|(x, y)| (strength.at(x, y), (x, y)))
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let around = NEIGHBOURS.iter().skip(1).map(|&(dx, dy)| (i64::from(dx), i64::from(dy)));
    let highest = around.into_iter().all(|(dx, dy)| strength.at(x + dx, y + dy) < value);
    let offset = |before: f32, after: f32| {
        let curve = 2.0f32.mul_add(-value, before + after);
        if curve < 0.0 {
            f64::from(((before - after) / (2.0 * curve)).clamp(-0.5, 0.5))
        } else {
            0.0
        }
    };
    let across = offset(strength.at(x - 1, y), strength.at(x + 1, y));
    let down = offset(strength.at(x, y - 1), strength.at(x, y + 1));
    let at = (to_f64(x) + across, to_f64(y) + down);
    (highest && value > 0.0).then_some((value, at))
}

/// The grid of light around `(x, y)`, made even, or none if flat.
fn grid(grey: &Plane, (x, y): (f64, f64)) -> Option<[f32; SIDE * SIDE]> {
    let mut grid = [0.0_f32; SIDE * SIDE];
    let half = (to_f64(i64::try_from(SIDE).unwrap_or(8)) - 1.0) / 2.0;
    for (at, slot) in grid.iter_mut().enumerate() {
        let (column, row) = (at % SIDE, at / SIDE);
        let place = |step: usize| (to_f64(i64::try_from(step).unwrap_or(0)) - half) * SPACING;
        *slot = between(grey, (x + place(column), y + place(row)));
    }
    let mean = grid.iter().sum::<f32>() / narrow(to_f64(i64::try_from(grid.len()).unwrap_or(1)));
    for value in &mut grid {
        *value -= mean;
    }
    let size = grid.iter().map(|value| value * value).sum::<f32>().sqrt();
    (size > FLAT).then(|| grid.map(|value| value / size))
}

/// The plane's value between its pixels.
fn between(plane: &Plane, (x, y): (f64, f64)) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let (right, below) = (narrow(x - left), narrow(y - top));
    let (column, row) = (whole_signed(left), whole_signed(top));
    let upper =
        (plane.at(column + 1, row) - plane.at(column, row)).mul_add(right, plane.at(column, row));
    let lower = (plane.at(column + 1, row + 1) - plane.at(column, row + 1))
        .mul_add(right, plane.at(column, row + 1));
    (lower - upper).mul_add(below, upper)
}

/// Pairs of corners, one in each photo, that are each other's best match
/// and clearly better than the next best.
pub(super) fn matches(first: &[Feature], second: &[Feature]) -> Vec<(usize, usize)> {
    let forward: Vec<Option<usize>> =
        first.par_iter().map(|feature| best(feature, second)).collect();
    let backward: Vec<Option<usize>> =
        second.par_iter().map(|feature| best(feature, first)).collect();
    (forward.iter().enumerate())
        .filter_map(|(at, found)| {
            found.filter(|&other| backward.get(other) == Some(&Some(at))).map(|other| (at, other))
        })
        .collect()
}

/// The feature among `others` nearest to `feature`, if clearly nearer than
/// the next.
fn best(feature: &Feature, others: &[Feature]) -> Option<usize> {
    let mut nearest = (f32::MAX, None);
    let mut second = f32::MAX;
    for (at, other) in others.iter().enumerate() {
        let likeness: f32 = feature.grid.iter().zip(&other.grid).map(|(a, b)| a * b).sum();
        let distance = 2.0f32.mul_add(-likeness, 2.0);
        if distance < nearest.0 {
            second = nearest.0;
            nearest = (distance, Some(at));
        } else if distance < second {
            second = distance;
        }
    }
    nearest.1.filter(|_| nearest.0 < RATIO * RATIO * second)
}

/// A count of pixels, rounded up, at least one.
fn whole(value: f64) -> u32 {
    u32::saturating_from(value.ceil().clamp(1.0, f64::from(u32::MAX)))
}

fn whole_signed(value: f64) -> i64 {
    i64::saturating_from(value)
}

fn to_f64(value: i64) -> f64 {
    f64::nearest_from(value)
}

fn narrow(value: f64) -> f32 {
    f32::nearest_from(value)
}

#[cfg(test)]
mod tests;
