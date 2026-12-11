//! Lining photos up by their median threshold bitmaps (Ward, 2003). Each
//! photo is split at its own median grey into dark and light, which a
//! change of exposure leaves nearly the same, and shifted to where it
//! differs least from the reference, from the coarsest scale to the finest.
//! Only shifts are found, not turns.

use std::ops::Range;

use image::GrayImage;
use rayon::prelude::*;

/// The most a photo is shifted, as a share of its shorter side.
const REACH: f64 = 0.04;
/// The coarsest scale keeps at least this many pixels on its shorter side.
const COARSEST: u32 = 32;
/// Greys this near the median are left out, being noise.
const NEAR: u8 = 4;
/// A pixel above the median.
const LIGHT: u8 = 1;
/// A pixel not near the median.
const SURE: u8 = 2;

/// One scale of a photo: each pixel light or not, and sure or not.
struct Bitmap {
    width: u32,
    height: u32,
    bits: Vec<u8>,
}

/// How far each photo is shifted from the reference: a photo shifted by
/// `(dx, dy)` shows at `(x + dx, y + dy)` what the reference shows at
/// `(x, y)`. The reference's own shift is nought.
pub(super) fn shifts(greys: &[&GrayImage], reference: usize) -> Vec<(i32, i32)> {
    let scales = greys.get(reference).map_or(0, |grey| scales(grey.width(), grey.height()));
    let pyramids: Vec<Vec<Bitmap>> = greys.par_iter().map(|grey| pyramid(grey, scales)).collect();
    let Some(fixed) = pyramids.get(reference) else { return vec![(0, 0); greys.len()] };
    pyramids.iter().map(|moving| shift(fixed, moving)).collect()
}

/// How many times the photo is halved: enough to reach [`REACH`], keeping
/// [`COARSEST`] pixels.
fn scales(width: u32, height: u32) -> usize {
    let short = f64::from(width.min(height));
    let reach = (short * REACH).max(1.0).log2().ceil();
    let room = (short / f64::from(COARSEST)).max(1.0).log2().floor();
    count(reach.min(room))
}

/// The photo's bitmaps, finest first.
fn pyramid(grey: &GrayImage, scales: usize) -> Vec<Bitmap> {
    let mut greys = vec![grey.clone()];
    for _ in 0..scales {
        let smaller = halved(greys.last().unwrap_or(grey));
        greys.push(smaller);
    }
    greys.iter().map(bitmap).collect()
}

/// The photo at half the size, each pixel the average of four.
fn halved(grey: &GrayImage) -> GrayImage {
    let (width, height) = (grey.width().div_ceil(2), grey.height().div_ceil(2));
    let (last_x, last_y) = (grey.width() - 1, grey.height() - 1);
    GrayImage::from_fn(width, height, |x, y| {
        let at = |dx: u32, dy: u32| {
            u16::from(grey.get_pixel((2 * x + dx).min(last_x), (2 * y + dy).min(last_y)).0[0])
        };
        let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
        image::Luma([u8::try_from(sum / 4).unwrap_or(u8::MAX)])
    })
}

/// Light where above the photo's median grey, sure where not near it.
fn bitmap(grey: &GrayImage) -> Bitmap {
    let median = median(grey);
    let bits = grey
        .as_raw()
        .par_iter()
        .map(|&value| {
            let light = if value > median { LIGHT } else { 0 };
            let sure = if value.abs_diff(median) > NEAR { SURE } else { 0 };
            light | sure
        })
        .collect();
    Bitmap { width: grey.width(), height: grey.height(), bits }
}

fn median(grey: &GrayImage) -> u8 {
    let mut counts = [0_usize; 256];
    for &value in grey.as_raw() {
        counts[usize::from(value)] += 1;
    }
    let half = grey.as_raw().len() / 2;
    let mut seen = 0;
    for (value, count) in counts.iter().enumerate() {
        seen += count;
        if seen > half {
            return u8::try_from(value).unwrap_or(u8::MAX);
        }
    }
    u8::MAX
}

/// The shift that makes `moving` differ least from `fixed`, found at the
/// coarsest scale and bettered at each finer one.
fn shift(fixed: &[Bitmap], moving: &[Bitmap]) -> (i32, i32) {
    let mut at = (0, 0);
    for (fixed, moving) in fixed.iter().zip(moving).rev() {
        let (x, y) = (at.0 * 2, at.1 * 2);
        let tried = NEIGHBOURS.iter().map(|&(dx, dy)| (x + dx, y + dy));
        let scored = tried.map(|shift| (differing(fixed, moving, shift), shift));
        at = scored
            .fold((f64::INFINITY, at), |best, next| if next.0 < best.0 { next } else { best })
            .1;
    }
    at
}

/// The shifts tried around the best so far, no shift first so that it
/// wins a tie.
const NEIGHBOURS: [(i32, i32); 9] =
    [(0, 0), (-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// The share of pixels both photos are sure of, where they overlap, that
/// one has light and the other dark.
fn differing(fixed: &Bitmap, moving: &Bitmap, shift: (i32, i32)) -> f64 {
    let (Some(xs), Some(ys)) = (overlap(fixed.width, shift.0), overlap(fixed.height, shift.1))
    else {
        return f64::INFINITY;
    };
    let rows = ys.into_par_iter().map(|y| row_differing(fixed, moving, y, &xs, shift));
    share(rows.reduce(|| (0, 0), |(a, b), (c, d)| (a + c, b + d)))
}

/// Of one row's pixels both photos are sure of, how many differ, and how
/// many there are.
fn row_differing(
    fixed: &Bitmap,
    moving: &Bitmap,
    y: u32,
    xs: &Range<u32>,
    (dx, dy): (i32, i32),
) -> (u64, u64) {
    let (Some(x), Some(moved)) = (xs.start.checked_add_signed(dx), y.checked_add_signed(dy)) else {
        return (0, 0);
    };
    let length = usize::try_from(xs.end - xs.start).unwrap_or(0);
    let a = fixed.bits.get(fixed.index(xs.start, y)..).unwrap_or_default();
    let b = moving.bits.get(moving.index(x, moved)..).unwrap_or_default();
    let both = a.iter().zip(b).take(length).filter(|&(a, b)| a & b & SURE != 0);
    both.fold((0, 0), |(off, all), (a, b)| (off + u64::from((a ^ b) & LIGHT), all + 1))
}

/// Where along a side of `length` a shift of `shift` keeps both photos,
/// if that is more than half of it.
fn overlap(length: u32, shift: i32) -> Option<Range<u32>> {
    let (whole, shift) = (i64::from(length), i64::from(shift));
    let (start, end) = ((-shift).max(0), (whole - shift).min(whole));
    (end - start > whole / 2).then_some(u32::try_from(start).ok()?..u32::try_from(end).ok()?)
}

impl Bitmap {
    fn index(&self, x: u32, y: u32) -> usize {
        usize::try_from(u64::from(y) * u64::from(self.width) + u64::from(x)).unwrap_or(usize::MAX)
    }
}

#[expect(clippy::cast_precision_loss, reason = "a share needs no more than f64 keeps")]
fn share((off, all): (u64, u64)) -> f64 {
    if all == 0 { f64::INFINITY } else { off as f64 / all as f64 }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=8 first"
)]
const fn count(value: f64) -> usize {
    value.clamp(0.0, 8.0) as usize
}
