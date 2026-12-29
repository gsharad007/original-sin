//! Raw files in cameras' own formats, a module for each maker's. Most are
//! TIFF underneath; what differs is where the sensor data is, how it is
//! packed, how much of the sensor saw light and what the black level is.
//! The colours come from the camera's own JPEG (see `fit`).

mod canon;
pub(super) mod cr3;
mod edge;
mod fuji;
mod nikon;
mod olympus;
mod packed;
mod panasonic;
mod pentax;
pub(super) mod said;
mod sony;

use std::borrow::Cow;

use super::filter::Pattern;
use super::sensor::{CROP_ORIGIN, CROP_SIZE, Readings};
use super::tiff::{Ifd, Order};
use sin_cast::NearestFrom;

const MAKE: u16 = 271;
const EXIF: u16 = 34665;
const MAKER_NOTE: u16 = 37500;
const EXIF_PATTERN: u16 = 41730;

/// A camera's raw data, the part that saw light, with what the file says
/// of its levels.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Camera {
    pub readings: Readings,
    /// Each colour's black level, and whether the file says it; when it
    /// does not, this is a guess the fit corrects.
    pub black: ([f32; 3], bool),
    /// How many bits the camera records a reading in.
    pub bits: u32,
}

/// Reads one of the formats.
type Read = fn(&[u8], &[Ifd<'_>]) -> Option<Camera>;

/// Whether a file starts as one of the formats does.
type Marked = fn(&[u8]) -> bool;

/// The formats told by how the file starts,
const MARKS: [(Marked, Read); 4] = [
    (fuji::is_raf, |bytes, _| fuji::read(bytes)),
    (cr3::is_cr3, |bytes, _| cr3::read(bytes)),
    (canon::is_cr2, canon::read),
    (panasonic::is_rw2, panasonic::read),
];
/// and those by whose camera it is.
const MAKES: [(&str, Read); 6] = [
    ("NIKON", nikon::read),
    ("SONY", sony::read),
    ("OLYMPUS", olympus::read),
    ("OM ", olympus::read),
    ("PENTAX", pentax::read),
    ("RICOH", pentax::read),
];

/// The sensor data of a raw file in a format read here, or none.
pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let marked = MARKS.iter().find(|(is_marked, _)| is_marked(bytes));
    let read = marked.map(|&(_, read)| read).or_else(|| by_make(found))?;
    read(bytes, found)
}

fn by_make(found: &[Ifd<'_>]) -> Option<Read> {
    let make = found.first()?.text(MAKE)?.trim().to_ascii_uppercase();
    let known = MAKES.iter().find(|(name, _)| make.starts_with(name));
    known.map(|&(_, read)| read)
}

/// The camera's maker note: where it starts in the file and its bytes.
fn maker_note<'a>(bytes: &'a [u8], main: &Ifd<'_>) -> Option<(usize, &'a [u8])> {
    note_of(&exif_of(bytes, main)?)
}

/// The maker note in this Exif directory.
fn note_of<'a>(exif: &Ifd<'a>) -> Option<(usize, &'a [u8])> {
    Some((exif.offset(MAKER_NOTE)?, exif.bytes(MAKER_NOTE)?))
}

/// The Exif directory: what the camera says of how the photo was taken.
fn exif_of<'a>(bytes: &'a [u8], main: &Ifd<'_>) -> Option<Ifd<'a>> {
    let at = usize::try_from(main.number_at(EXIF, 0)?).ok()?;
    Ifd::read(bytes, main.order(), at).map(|(exif, _)| exif)
}

/// The colour filter as Exif gives it: how often it repeats across and
/// down, always every 2 by 2 places here, then its colours.
fn exif_pattern(exif: &Ifd<'_>) -> Option<Pattern> {
    let &[_, _, _, _, a, b, c, d] = exif.bytes(EXIF_PATTERN)? else { return None };
    Pattern::of(&[a, b, c, d])
}

/// The part of the sensor the camera says to show, by its corner and
/// size, from the tags a DNG has for it too.
fn crop_of(raw: &Ifd<'_>) -> Option<((usize, usize), (usize, usize))> {
    Some((two(raw, CROP_ORIGIN)?, crop_size(raw)?))
}

/// The size of the part to show.
pub(super) fn crop_size(raw: &Ifd<'_>) -> Option<(usize, usize)> {
    two(raw, CROP_SIZE)
}

/// A tag's two numbers.
fn two(ifd: &Ifd<'_>, tag: u16) -> Option<(usize, usize)> {
    let &[a, b] = &ifd.numbers(tag)?[..] else { return None };
    Some((usize::try_from(a).ok()?, usize::try_from(b).ok()?))
}

/// Each colour's black level, and whether the file gave them.
fn told(black: Option<[f32; 3]>) -> ([f32; 3], bool) {
    (black.unwrap_or_default(), black.is_some())
}

/// Black levels given red, green, green and blue: one for each colour.
fn by_colour(levels: &[u64]) -> Option<[f32; 3]> {
    let [red, green, other, blue] = levels[..] else { return None };
    Some([f32::nearest_from(red), f32::nearest_from(green + other) / 2.0, f32::nearest_from(blue)])
}

/// Each reading of `count` stored in two bytes in the file's order.
fn words(order: Order, data: &[u8], count: usize) -> Option<Vec<u16>> {
    (data.len() >= count.checked_mul(2)?)
        .then(|| (0..count).map(|index| order.u16(data, index * 2).unwrap_or(0)).collect())
}

/// One strip's bytes: the whole of the sensor data where it is kept in
/// one piece.
fn strip<'a>(bytes: &'a [u8], ifd: &Ifd<'_>) -> Option<&'a [u8]> {
    part(bytes, ifd.number_at(273, 0)?, ifd.number_at(279, 0)?)
}

/// The sensor data put together from however many strips it is in.
fn strips<'a>(bytes: &'a [u8], ifd: &Ifd<'_>) -> Option<Cow<'a, [u8]>> {
    let (starts, lengths) = (ifd.numbers(273)?, ifd.numbers(279)?);
    if starts.len() == 1 {
        return strip(bytes, ifd).map(Cow::Borrowed);
    }
    let parts = starts.into_iter().zip(lengths).map(|(start, length)| part(bytes, start, length));
    Some(Cow::Owned(parts.collect::<Option<Vec<_>>>()?.concat()))
}

fn part(bytes: &[u8], start: u64, length: u64) -> Option<&[u8]> {
    let (start, length) = (usize::try_from(start).ok()?, usize::try_from(length).ok()?);
    bytes.get(start..start.checked_add(length)?)
}

#[cfg(test)]
mod tests;
