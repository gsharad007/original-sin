//! Where the prints lie on a scan.
//!
//! The scan is looked at small. What differs from the background, which
//! the scan's border shows, or lies on a clear edge, is marked; gaps in a
//! print's edge are closed and what the edge holds is filled, so a white
//! sky in a print still counts; then specks and thin lines, such as the
//! shadow of the lid, are wiped out. Each part left is a print, fitted
//! with the smallest rectangle that holds it.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use image::{Rgb, RgbImage};
use rayon::prelude::*;

use super::{Print, float, index};
use crate::made::Deep;
use sin_cast::SaturatingFrom;

/// The longer side of the scan as it is looked at, in pixels.
const LOOKED_AT: u32 = 800;
/// The least difference from the background, or across an edge, that
/// marks a print, in 8-bit levels.
const LEAST: u8 = 28;
/// The smallest print, as a share of the scan's area.
const SMALLEST: f64 = 0.01;
/// The narrowest print, as a share of the scan's shorter side.
const NARROWEST: f64 = 0.04;
/// The widest gap closed in a print's edge, and the widest speck wiped
/// out, as a share of the scan's shorter side.
const GAP: f64 = 0.006;
/// What is cut off each side of a print, in pixels of the scan looked at:
/// the edge pixels that are part print and part background.
const INSET: f64 = 1.5;
/// Prints leaning less than this are taken as level, in radians.
const LEVEL: f64 = 0.002;

/// The prints on the scan, in reading order: top to bottom, and left to
/// right along each row.
#[must_use]
pub fn find(scan: &Deep) -> Vec<Print> {
    let Some((small, factor)) = shrunk(scan) else { return Vec::new() };
    let shape = Shape { width: index(small.width()), height: index(small.height()) };
    let gap = whole(GAP * float(shape.width.min(shape.height))).max(1);
    let closed = shape.grow(&shape.grow(&marked(&small), gap, true), gap, false);
    let filled = shape.filled(&closed);
    let opened = shape.grow(&shape.grow(&filled, gap, false), gap, true);
    let fitted = shape.regions(&opened).into_iter().filter_map(|region| shape.fitted(&region));
    reading_order(fitted.map(|print| full_size(print, factor)).collect())
}

/// The scan looked at small, each pixel the mean of a square of the
/// scan's, and how many pixels across that square is; none for a scan too
/// small to look at.
fn shrunk(scan: &Deep) -> Option<(RgbImage, u32)> {
    let factor = scan.width().max(scan.height()).div_ceil(LOOKED_AT).max(1);
    let (width, height) = (scan.width() / factor, scan.height() / factor);
    if width.min(height) < 8 {
        return None;
    }
    let mut small = RgbImage::new(width, height);
    small.par_chunks_mut(3 * index(width)).enumerate().for_each(|(row, pixels)| {
        let top = u32::try_from(row).unwrap_or(0) * factor;
        for (column, pixel) in (0..).zip(pixels.as_chunks_mut::<3>().0.iter_mut()) {
            *pixel = averaged(scan, (column * factor, top), factor);
        }
    });
    Some((small, factor))
}

fn averaged(scan: &Deep, (left, top): (u32, u32), factor: u32) -> [u8; 3] {
    let mut sum = [0_u64; 3];
    for y in top..top + factor {
        for x in left..left + factor {
            for (total, value) in sum.iter_mut().zip(scan.get_pixel(x, y).0) {
                *total += u64::from(value);
            }
        }
    }
    let count = u64::from(factor * factor) * 257;
    sum.map(|total| u8::try_from(total / count).unwrap_or(u8::MAX))
}

/// Which pixels differ from the background, or lie on an edge, by more
/// than the background's own noise and at least [`LEAST`].
fn marked(small: &RgbImage) -> Vec<bool> {
    let border = border(small);
    let channel = |pick: fn(&[u8; 3]) -> u8| median(border.iter().map(|p| pick(&p.0)));
    let background = [channel(|p| p[0]), channel(|p| p[1]), channel(|p| p[2])];
    let off = |p: &Rgb<u8>| p.0.iter().zip(background).map(|(&a, b)| a.abs_diff(b)).max();
    let noise = median(border.iter().map(|p| off(p).unwrap_or(0)));
    let least = LEAST.max(noise.saturating_mul(3).saturating_add(12));
    let luma: Vec<u8> = small.pixels().map(|p| luma(p.0)).collect();
    let width = index(small.width());
    let edge = |at: usize| edge(&luma, width, at);
    small
        .pixels()
        .enumerate()
        .map(|(at, p)| off(p).unwrap_or(0) >= least || edge(at) >= least)
        .collect()
}

/// The pixels within a hundredth of the shorter side of the scan's edge,
/// and at least two.
fn border(small: &RgbImage) -> Vec<Rgb<u8>> {
    let (width, height) = small.dimensions();
    let band = (width.min(height) / 100).max(2);
    let near = |x: u32, y: u32| x < band || y < band || x + band >= width || y + band >= height;
    small.enumerate_pixels().filter(|&(x, y, _)| near(x, y)).map(|(_, _, p)| *p).collect()
}

fn median(values: impl Iterator<Item = u8>) -> u8 {
    let mut counts = [0_usize; 256];
    let mut total = 0;
    for value in values {
        if let Some(count) = counts.get_mut(usize::from(value)) {
            *count += 1;
        }
        total += 1;
    }
    let mut seen = 0;
    let found = (0..=u8::MAX).zip(counts).find(|&(_, count)| {
        seen += count;
        2 * seen > total
    });
    found.map_or(0, |(value, _)| value)
}

fn luma([r, g, b]: [u8; 3]) -> u8 {
    let weighted = u32::from(r) * 54 + u32::from(g) * 183 + u32::from(b) * 19;
    u8::try_from(weighted >> 8).unwrap_or(u8::MAX)
}

/// How sharply the brightness changes across the pixel, either way.
fn edge(luma: &[u8], width: usize, at: usize) -> u8 {
    let (x, height) = (at % width, luma.len() / width);
    let y = at / width;
    let step = |before: usize, after: usize| {
        luma.get(after).zip(luma.get(before)).map_or(0, |(after, before)| after.abs_diff(*before))
    };
    let across = step(if x > 0 { at - 1 } else { at }, if x + 1 < width { at + 1 } else { at });
    let down =
        step(if y > 0 { at - width } else { at }, if y + 1 < height { at + width } else { at });
    across.max(down)
}

/// The size of the scan looked at, and what is done on its pixels.
struct Shape {
    width: usize,
    height: usize,
}

#[expect(
    clippy::indexing_slicing,
    reason = "every place is a pixel of the shape: masks hold width * height values, as asserted, \
              and at, neighbours and corners keep inside it"
)]
impl Shape {
    /// The mask with `value` spread `reach` pixels each way, in a square:
    /// marks grown when true, and shrunk when false.
    fn grow(&self, mask: &[bool], reach: usize, value: bool) -> Vec<bool> {
        let across = self.pass(mask, reach, value, true);
        self.pass(&across, reach, value, false)
    }

    /// One way of [`Shape::grow`]: along each row, or each column.
    fn pass(&self, mask: &[bool], reach: usize, value: bool, rows: bool) -> Vec<bool> {
        let (lines, length) =
            if rows { (self.height, self.width) } else { (self.width, self.height) };
        debug_assert_eq!(mask.len(), self.width * self.height, "a mask of the shape");
        let width = self.width;
        let at =
            move |line: usize, i: usize| if rows { line * width + i } else { i * width + line };
        let mut out = vec![!value; mask.len()];
        for line in 0..lines {
            let mut count = (0..reach.min(length)).filter(|&i| mask[at(line, i)] == value).count();
            for i in 0..length {
                count += usize::from(i + reach < length && mask[at(line, i + reach)] == value);
                count -= usize::from(i > reach && mask[at(line, i - reach - 1)] == value);
                out[at(line, i)] = (count > 0) == value;
            }
        }
        out
    }

    /// The marks with every hole in them filled: whatever the background
    /// around the edge of the scan cannot reach.
    fn filled(&self, mask: &[bool]) -> Vec<bool> {
        debug_assert_eq!(mask.len(), self.width * self.height, "a mask of the shape");
        let mut outside = vec![false; mask.len()];
        let mut stack: Vec<usize> = self.border().filter(|&at| !mask[at]).collect();
        while let Some(at) = stack.pop() {
            if !outside[at] && !mask[at] {
                outside[at] = true;
                stack.extend(self.neighbours(at));
            }
        }
        outside.into_iter().map(|out| !out).collect()
    }

    fn border(&self) -> impl Iterator<Item = usize> + '_ {
        let (width, height) = (self.width, self.height);
        let rows = (0..width).flat_map(move |x| [x, (height - 1) * width + x]);
        rows.chain((0..height).flat_map(move |y| [y * width, y * width + width - 1]))
    }

    fn neighbours(&self, at: usize) -> impl Iterator<Item = usize> {
        let (x, y) = (at % self.width, at / self.width);
        let (width, height) = (self.width, self.height);
        [
            (x > 0).then(|| at - 1),
            (x + 1 < width).then(|| at + 1),
            (y > 0).then(|| at - width),
            (y + 1 < height).then(|| at + width),
        ]
        .into_iter()
        .flatten()
    }

    /// Each part of the marks that touches itself, as its pixels.
    fn regions(&self, mask: &[bool]) -> Vec<Vec<usize>> {
        debug_assert_eq!(mask.len(), self.width * self.height, "a mask of the shape");
        let mut seen = vec![false; mask.len()];
        let mut regions = Vec::new();
        for start in 0..mask.len() {
            if !mask[start] || seen[start] {
                continue;
            }
            regions.push(self.region_from(start, mask, &mut seen));
        }
        regions
    }

    /// The marked pixels joined to `start`, each marked in `seen`.
    fn region_from(&self, start: usize, mask: &[bool], seen: &mut [bool]) -> Vec<usize> {
        seen[start] = true;
        let (mut stack, mut region) = (vec![start], Vec::new());
        while let Some(at) = stack.pop() {
            region.push(at);
            let new: Vec<usize> = self.neighbours(at).filter(|&n| mask[n] && !seen[n]).collect();
            for &next in &new {
                seen[next] = true;
            }
            stack.extend(new);
        }
        region
    }

    /// The smallest rectangle that holds the region, if it is large and
    /// wide enough to be a print.
    fn fitted(&self, region: &[usize]) -> Option<Print> {
        let area = float(self.width) * float(self.height);
        if float(region.len()) < SMALLEST * area {
            return None;
        }
        let print = smallest(&hull(self.corners(region)))?;
        let narrowest = NARROWEST * float(self.width.min(self.height));
        (print.size.0.min(print.size.1) >= narrowest).then_some(print)
    }

    /// The corners of the first and last pixel of the region on each row.
    fn corners(&self, region: &[usize]) -> Vec<(i32, i32)> {
        let mut rows = vec![(usize::MAX, 0); self.height];
        for &at in region {
            let (low, high) = &mut rows[at / self.width];
            (*low, *high) = ((*low).min(at % self.width), (*high).max(at % self.width));
        }
        let side = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        let filled = (0..).zip(rows).filter(|&(_, (low, high))| low <= high);
        let corners = filled.flat_map(|(y, (low, high))| {
            let (left, right) = (side(low), side(high) + 1);
            [(left, y), (left, y + 1), (right, y), (right, y + 1)]
        });
        corners.collect()
    }
}

/// The points' convex hull, going round (Andrew's monotone chain).
pub(super) fn hull(mut points: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    points.sort_unstable();
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut lower = chain(points.iter().copied());
    let mut upper = chain(points.iter().rev().copied());
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// One side of the hull: the points kept turning left.
fn chain(points: impl Iterator<Item = (i32, i32)>) -> Vec<(i32, i32)> {
    let turn = |o: (i32, i32), a: (i32, i32), b: (i32, i32)| {
        let (o, a, b) = ((i64::from(o.0), i64::from(o.1)), (a.0, a.1), (b.0, b.1));
        (i64::from(a.0) - o.0) * (i64::from(b.1) - o.1)
            - (i64::from(a.1) - o.1) * (i64::from(b.0) - o.0)
    };
    let mut kept: Vec<(i32, i32)> = Vec::new();
    for point in points {
        while let [.., o, a] = kept[..] {
            if turn(o, a, point) > 0 {
                break;
            }
            kept.pop();
        }
        kept.push(point);
    }
    kept
}

/// The smallest rectangle around the hull: one of its sides lies along a
/// side of the hull, so each is tried.
pub(super) fn smallest(hull: &[(i32, i32)]) -> Option<Print> {
    let points: Vec<(f64, f64)> = hull.iter().map(|&(x, y)| (f64::from(x), f64::from(y))).collect();
    let sides = points.iter().zip(points.iter().cycle().skip(1));
    let fits = sides.filter_map(|(&a, &b)| {
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        (length > 0.0).then(|| along(&points, ((b.0 - a.0) / length, (b.1 - a.1) / length)))
    });
    let best = fits.min_by(|a, b| (a.size.0 * a.size.1).total_cmp(&(b.size.0 * b.size.1)))?;
    Some(upright(best))
}

/// The rectangle around the points with its top edge along `(ux, uy)`.
fn along(points: &[(f64, f64)], (ux, uy): (f64, f64)) -> Print {
    let span = |project: &dyn Fn((f64, f64)) -> f64| {
        let values = points.iter().map(|&p| project(p));
        values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let (u_lo, u_hi) = span(&|(x, y)| x.mul_add(ux, y * uy));
    let (v_lo, v_hi) = span(&|(x, y)| y.mul_add(ux, -(x * uy)));
    let (mu, mv) = (f64::midpoint(u_lo, u_hi), f64::midpoint(v_lo, v_hi));
    let centre = (mu.mul_add(ux, -(mv * uy)), mu.mul_add(uy, mv * ux));
    Print { centre, size: (u_hi - u_lo, v_hi - v_lo), angle: uy.atan2(ux) }
}

/// The same rectangle, its top the side that leans least.
fn upright(print: Print) -> Print {
    let turns = ((print.angle - FRAC_PI_4) / FRAC_PI_2).ceil();
    let angle = turns.mul_add(-FRAC_PI_2, print.angle);
    let odd = turns.rem_euclid(2.0) > 0.5;
    let size = if odd { (print.size.1, print.size.0) } else { print.size };
    Print { size, angle, ..print }
}

/// The print in the scan's own pixels, its mixed edge cut off, and level
/// when it all but is.
fn full_size(print: Print, factor: u32) -> Print {
    let scale = f64::from(factor);
    let inset = 2.0 * INSET * scale;
    let cut = |length: f64| length.mul_add(scale, -inset).max(1.0);
    let size = (cut(print.size.0), cut(print.size.1));
    let angle = if print.angle.abs() < LEVEL { 0.0 } else { print.angle };
    Print { centre: (print.centre.0 * scale, print.centre.1 * scale), size, angle }
}

/// Whether `print` lies in the row that starts with `first`.
fn near(first: &Print, print: &Print) -> bool {
    print.centre.1 - first.centre.1 < first.size.1 / 2.0
}

/// The prints top to bottom, a row being those whose middles lie within
/// half the first one's height of it, each row left to right.
fn reading_order(mut prints: Vec<Print>) -> Vec<Print> {
    prints.sort_by(|a, b| a.centre.1.total_cmp(&b.centre.1));
    let mut rows: Vec<Vec<Print>> = Vec::new();
    for print in prints {
        match rows.last_mut() {
            Some(row) if row.first().is_some_and(|first| near(first, &print)) => row.push(print),
            _ => rows.push(vec![print]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.centre.0.total_cmp(&b.centre.0));
    }
    rows.into_iter().flatten().collect()
}

/// A count of pixels, rounded.
fn whole(length: f64) -> usize {
    usize::saturating_from(length.round().max(0.0))
}
