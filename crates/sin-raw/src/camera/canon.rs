//! Canon's CR2: TIFF whose fourth directory holds the sensor as lossless
//! JPEG, its rows cut into slices side by side. The maker note says which
//! part of the sensor saw light; the covered pixels to its left give the
//! black level.

use super::super::filter::Pattern;
use super::super::ljpeg;
use super::super::sensor::Readings;
use super::super::tiff::{self, Ifd};
use super::{Camera, maker_note, strip};
use sin_cast::NearestFrom;

const SLICES: u16 = 50752;
const FILTER: u16 = 50656;
const SENSOR: u16 = 0x00e0;

/// A part of the sensor, by its corner and size.
pub(super) type Area = ((usize, usize), (usize, usize));

/// Whether the bytes are a CR2: TIFF with Canon's mark after the header.
pub(super) fn is_cr2(bytes: &[u8]) -> bool {
    tiff::header(bytes).is_some() && bytes.get(8..10) == Some(b"CR")
}

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let main = found.first()?;
    let raw = raw_of(found)?;
    // WHY: three components are the small raw sizes, not colours through a filter
    let decoded = ljpeg::decode(strip(bytes, raw)?).filter(|decoded| decoded.components != 3)?;
    let (width, samples) = unsliced(&decoded, slices_of(raw).as_deref())?;
    let height = samples.len() / width;
    let readings = Readings::new((width, height), pattern(raw), samples)?;
    let note = maker_note(bytes, main).and_then(|(at, _)| Ifd::read(bytes, main.order(), at));
    let area = note.and_then(|(note, _)| area(&note));
    lit(readings, area, u32::from(decoded.precision))
}

/// The part of the readings that saw light, all of them if the camera
/// does not say, and the black level the covered ones give.
pub(super) fn lit(readings: Readings, area: Option<Area>, bits: u32) -> Option<Camera> {
    let ((left, top), size) = area.unwrap_or(((0, 0), (readings.width, readings.height)));
    let black = black(&readings, left, (top, size.1));
    Some(Camera { readings: readings.cropped((left, top), size)?, black, bits })
}

/// The directory that holds the sensor's readings.
fn raw_of<'b, 'a>(found: &'b [Ifd<'a>]) -> Option<&'b Ifd<'a>> {
    found.iter().find(|ifd| ifd.has(SLICES) || ifd.has(FILTER)).or_else(|| found.get(3))
}

/// How the readings are cut into slices, when the file says so plainly.
fn slices_of(raw: &Ifd<'_>) -> Option<Vec<u64>> {
    let plain = |slices: &Vec<u64>| slices.len() == 3 && slices.first().is_some_and(|&f| f > 0);
    raw.numbers(SLICES).filter(plain)
}

/// The sensor's rows from the decoded frame. Its samples fill each slice
/// in turn, top to bottom, the last slice of its own width.
fn unsliced(decoded: &ljpeg::Decoded, slices: Option<&[u64]>) -> Option<(usize, Vec<u16>)> {
    let samples = &decoded.samples;
    let Some(&[count, each, last]) = slices else {
        return Some((decoded.width * decoded.components, samples.clone()));
    };
    let (count, each, last) =
        (usize::try_from(count).ok()?, usize::try_from(each).ok()?, usize::try_from(last).ok()?);
    let width = count.checked_mul(each)?.checked_add(last)?;
    if width == 0 || !samples.len().is_multiple_of(width) {
        return None;
    }
    Some((width, filled(samples, (count, each, last), width)?))
}

/// The slices' samples, each taken in turn, put side by side.
fn filled(
    samples: &[u16],
    (count, each, last): (usize, usize, usize),
    width: usize,
) -> Option<Vec<u16>> {
    let height = samples.len() / width;
    let mut out = vec![0_u16; samples.len()];
    let mut taken = 0;
    for slice in 0..=count {
        let wide = if slice < count { each } else { last };
        for row in 0..height {
            let start = row * width + slice * each;
            out.get_mut(start..start + wide)?.copy_from_slice(samples.get(taken..taken + wide)?);
            taken += wide;
        }
    }
    Some(out)
}

/// The filter's pattern from Canon's own tag, red, green, green and blue
/// at the top left when it says nothing.
fn pattern(raw: &Ifd<'_>) -> Pattern {
    Pattern::Bayer(match raw.number_at(FILTER, 0) {
        Some(2) => [[1, 0], [2, 1]],
        Some(3) => [[1, 2], [0, 1]],
        Some(4) => [[2, 1], [1, 0]],
        _ => [[0, 1], [1, 2]],
    })
}

/// The part of the sensor that saw light, by its corner and size, from
/// the maker note's sensor information (its edges count as inside).
pub(super) fn area(note: &Ifd<'_>) -> Option<Area> {
    let info = note.numbers(SENSOR)?;
    let edge = |index: usize| usize::try_from(*info.get(index)?).ok();
    let (left, top, right, bottom) = (edge(5)?, edge(6)?, edge(7)?, edge(8)?);
    (right > left && bottom > top).then(|| ((left, top), (right - left + 1, bottom - top + 1)))
}

/// The black level of each colour: what the covered pixels left of the
/// lit part read, from the middle of that strip. With no strip to read,
/// a guess of nought.
fn black(readings: &Readings, left: usize, (top, rows): (usize, usize)) -> ([f32; 3], bool) {
    if left < 8 {
        return ([0.0; 3], false);
    }
    let strip = (top..(top + rows).min(readings.height))
        .flat_map(|y| (left / 4..left * 3 / 4).map(move |x| (x, y)));
    let mut totals = [(0_u64, 0_u64); 3];
    for (x, y) in strip {
        let reading = readings.samples.get(y * readings.width + x).copied().unwrap_or_default();
        let colour = readings.pattern.colour(x, y);
        totals.get_mut(colour).into_iter().for_each(|(sum, count)| {
            (*sum, *count) = (*sum + u64::from(reading), *count + 1);
        });
    }
    if totals.iter().any(|&(_, count)| count == 0) {
        return ([0.0; 3], false);
    }
    let black = totals
        .map(|(sum, count)| f32::nearest_from(f64::nearest_from(sum) / f64::nearest_from(count)));
    (black, true)
}

#[cfg(test)]
mod tests;
