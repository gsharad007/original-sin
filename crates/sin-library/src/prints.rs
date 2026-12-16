//! Prints laid on a scanner, found on the scan, straightened and cut out.
//!
//! The scanner's lid shows as a plain background around the prints, so
//! whatever differs from it, or has a clear edge, is part of a print. Each
//! print is fitted with the smallest rectangle that holds it, at whatever
//! angle it lies, and cut out level: upright as it lay, to within 45 degrees.

mod find;

use std::path::Path;

use rayon::prelude::*;
use sin_core::Facts;

pub use self::find::find;
#[cfg(test)]
use self::find::{hull, smallest};
use crate::made::{self, Deep, Format, Source};

/// What each print's name says it is, with its number:
/// `scan (print 2).jpg`.
pub const WHAT: &str = "print";

/// A print on a scan: its middle, its width and height, and how far its
/// top edge leans, clockwise in radians; all in the scan's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    pub centre: (f64, f64),
    pub size: (f64, f64),
    pub angle: f64,
}

/// Finds the prints on the scan and saves each beside it as a JPEG.
///
/// Each keeps what the scan says, and what the library needs to know of
/// each is given in reading order. A scan with no prints found gives
/// none.
///
/// # Errors
///
/// When the scan cannot be read or a print cannot be saved; the prints
/// saved before then are taken back, so a scan is split whole or not at
/// all.
pub fn split(root: &Path, source: &Source) -> Result<Vec<Facts>, String> {
    let scan = made::read(root, source)?;
    let named = |error: std::io::Error| format!("{}: {error}", source.origin.relative.display());
    let save = |(number, print): (usize, &Print)| {
        let what = format!("{WHAT} {}", number + 1);
        made::save(root, &cut(&scan, print), &source.origin, &what, Format::Jpeg).map_err(named)
    };
    let mut saved: Vec<Facts> = Vec::new();
    for found in find(&scan).iter().enumerate() {
        match save(found) {
            Ok(facts) => saved.push(facts),
            Err(why) => {
                for facts in &saved {
                    drop(std::fs::remove_file(root.join(&facts.path)));
                }
                return Err(why);
            }
        }
    }
    Ok(saved)
}

/// The print cut out of the scan and turned level.
#[must_use]
pub fn cut(scan: &Deep, print: &Print) -> Deep {
    let (width, height) = (pixels(print.size.0), pixels(print.size.1));
    let (half_w, half_h) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    let (mut x, y) = print.centre;
    if print.angle == 0.0 {
        // WHY: level prints are cut on whole pixels, so nothing is blurred
        x = (x - half_w).round() + half_w;
    }
    let centre = (x, (y - half_h).round() + half_h);
    let (sin, cos) = print.angle.sin_cos();
    let mut out = Deep::new(width, height);
    out.par_chunks_mut(3 * index(width)).enumerate().for_each(|(row, samples)| {
        let down = float(row) + 0.5 - half_h;
        for (column, pixel) in samples.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let across = float(column) + 0.5 - half_w;
            let at_x = across.mul_add(cos, -(down * sin)) + centre.0;
            *pixel = sample(scan, (at_x, across.mul_add(sin, down * cos) + centre.1));
        }
    });
    out
}

/// The scan's colour at a point, mixed from the four pixels around it,
/// the nearest edge pixel's beyond it.
fn sample(scan: &Deep, (x, y): (f64, f64)) -> [u16; 3] {
    let (last_x, last_y) = (scan.width().saturating_sub(1), scan.height().saturating_sub(1));
    let x = (x - 0.5).clamp(0.0, f64::from(last_x));
    let y = (y - 0.5).clamp(0.0, f64::from(last_y));
    let (left, top) = (floored(x), floored(y));
    let (tx, ty) = (x - x.floor(), y - y.floor());
    let (right, bottom) = ((left + 1).min(last_x), (top + 1).min(last_y));
    let at = |column, row| scan.get_pixel(column, row).0.map(f64::from);
    let (nw, ne) = (at(left, top), at(right, top));
    let (sw, se) = (at(left, bottom), at(right, bottom));
    std::array::from_fn(|i| {
        let upper = (ne[i] - nw[i]).mul_add(tx, nw[i]);
        let lower = (se[i] - sw[i]).mul_add(tx, sw[i]);
        level((lower - upper).mul_add(ty, upper))
    })
}

/// The whole pixels below a point's place, never below none.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to what a u32 holds first"
)]
fn floored(place: f64) -> u32 {
    place.floor().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// A length in whole pixels, never below one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to what a u32 holds first"
)]
fn pixels(length: f64) -> u32 {
    length.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

/// A 16-bit level, rounded.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to what a u16 holds first"
)]
fn level(value: f64) -> u16 {
    value.round().clamp(0.0, f64::from(u16::MAX)) as u16
}

fn float(count: usize) -> f64 {
    u32::try_from(count).map_or_else(|_| f64::from(u32::MAX), f64::from)
}

fn index(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests;
