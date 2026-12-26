//! Prints laid on a scanner, found on the scan, straightened and cut out.
//!
//! The scanner's lid shows as a plain background around the prints, so
//! whatever differs from it, or has a clear edge, is part of a print. Each
//! print is fitted with the smallest rectangle that holds it, at whatever
//! angle it lies, and cut out level: upright as it lay, to within 45 degrees.

mod find;

use std::path::Path;

use rayon::prelude::*;
use sin_catalog::Making;
use sin_core::Facts;

pub use self::find::find;
#[cfg(test)]
use self::find::{hull, smallest};
use sin_cast::{SaturatingFrom, pixel_count};
use sin_imaging::channels::between;
use sin_output::made::{self, Deep, Format, Source};

/// What each print's name says it is, with its number:
/// `scan (print 2).jpg`.
pub const WHAT: &str = "print";

/// A print on a scan: its middle, its width and height, and how far its
/// top edge leans, clockwise in radians; all in the scan's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    /// The print's middle, across and down.
    pub centre: (f64, f64),
    /// Its width and height.
    pub size: (f64, f64),
    /// How far its top edge leans, clockwise in radians.
    pub angle: f64,
}

impl Print {
    /// Which print of a scan this is, counted from one, and where it lay on
    /// it, read back from what it says; none if it does not say so.
    #[must_use]
    pub fn from_making(making: &Making) -> Option<(usize, Self)> {
        let number = making.what.strip_prefix(WHAT)?.trim_start().parse().ok()?;
        let pair = |across, down| making.value::<f64>(across).zip(making.value::<f64>(down));
        let (centre, size) = (pair("CentreX", "CentreY")?, pair("Width", "Height")?);
        let print = Self { centre, size, angle: making.value("Angle")? };
        let numbers = [centre.0, centre.1, size.0, size.1, print.angle];
        numbers.iter().all(|number| number.is_finite()).then_some((number, print))
    }

    /// Whether it is no larger than a print that lies on the scan can be.
    fn fits(&self, scan: &Deep) -> bool {
        let across = f64::from(scan.width()).hypot(f64::from(scan.height()));
        let most = 1.0..=across.ceil() + 1.0;
        most.contains(&self.size.0) && most.contains(&self.size.1)
    }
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
    let mut saved: Vec<Facts> = Vec::new();
    for (number, print) in (1..).zip(find(&scan)) {
        match save(root, (source, &scan), (number, &print)) {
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

/// Cuts one print out of the scan again, from where it lay on it, and saves
/// it beside the scan under a new name.
///
/// # Errors
///
/// When the scan cannot be read, the print never lay on it, or it cannot
/// be saved.
pub fn again(
    root: &Path,
    source: &Source,
    (number, print): (usize, &Print),
) -> Result<Facts, String> {
    let scan = made::read(root, source)?;
    if !print.fits(&scan) {
        let scan = source.origin.relative.display();
        return Err(format!("The print is larger than {scan}, which it is said to lie on."));
    }
    save(root, (source, &scan), (number, print))
}

/// Saves one print, cut out of the scan as it was read, beside it.
fn save(
    root: &Path,
    (source, scan): (&Source, &Deep),
    (number, print): (usize, &Print),
) -> Result<Facts, String> {
    let making = making(source, number, print);
    made::save(root, &cut(scan, print), &source.origin, &making, Format::Jpeg)
        .map_err(|error| format!("{}: {error}", source.origin.relative.display()))
}

/// How a print is made: from the scan, where it lies on it.
fn making(source: &Source, number: usize, print: &Print) -> Making {
    let ((x, y), (width, height)) = (print.centre, print.size);
    Making::new(&format!("{WHAT} {number}"), vec![source.original()])
        .with("CentreX", &x)
        .with("CentreY", &y)
        .with("Width", &width)
        .with("Height", &height)
        .with("Angle", &print.angle)
}

/// The print cut out of the scan and turned level.
#[must_use]
pub fn cut(scan: &Deep, print: &Print) -> Deep {
    let (width, height) = (pixel_count(print.size.0), pixel_count(print.size.1));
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
    let upper = between(at(left, top), at(right, top), tx);
    let lower = between(at(left, bottom), at(right, bottom), tx);
    between(upper, lower, ty).map(level)
}

/// The whole pixels below a point's place, never below none.
fn floored(place: f64) -> u32 {
    u32::saturating_from(place.floor().clamp(0.0, f64::from(u32::MAX)))
}

/// A 16-bit level, rounded.
fn level(value: f64) -> u16 {
    u16::saturating_from(value.round().clamp(0.0, f64::from(u16::MAX)))
}

fn float(count: usize) -> f64 {
    u32::try_from(count).map_or_else(|_| f64::from(u32::MAX), f64::from)
}

fn index(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests;
