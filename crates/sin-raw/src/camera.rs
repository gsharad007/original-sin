//! Raw files in cameras' own formats: Canon's CR2, Nikon's NEF and Sony's
//! ARW. Each is TIFF underneath; what differs is where the sensor data
//! is, how it is packed, how much of the sensor saw light and what the
//! black level is. The colours come from the camera's own JPEG (see
//! `fit`).

mod canon;
mod nikon;
mod sony;

use super::sensor::Readings;
use super::tiff::{Ifd, Order};

const MAKE: u16 = 271;
const EXIF: u16 = 34665;
const MAKER_NOTE: u16 = 37500;
const CFA_REPEAT: u16 = 33421;
const CFA_PATTERN: u16 = 33422;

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

/// The sensor data of a raw file in a format read here, or none.
pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    if canon::is_cr2(bytes) {
        return canon::read(bytes, found);
    }
    let make = found.first()?.text(MAKE)?.trim().to_ascii_uppercase();
    if make.starts_with("NIKON") {
        nikon::read(bytes, found)
    } else if make.starts_with("SONY") {
        sony::read(bytes, found)
    } else {
        None
    }
}

/// The camera's maker note: where it starts in the file and its bytes.
fn maker_note<'a>(bytes: &'a [u8], main: &Ifd<'_>) -> Option<(usize, &'a [u8])> {
    let at = usize::try_from(main.number_at(EXIF, 0)?).ok()?;
    let (exif, _) = Ifd::read(bytes, main.order(), at)?;
    let start = exif.offset(MAKER_NOTE)?;
    let length = exif.bytes(MAKER_NOTE)?.len();
    Some((start, bytes.get(start..start + length)?))
}

/// A colour filter repeating every 2 by 2 pixels, from the TIFF tags.
fn pattern(ifd: &Ifd<'_>) -> Option<[[u8; 2]; 2]> {
    let repeat = ifd.numbers(CFA_REPEAT).unwrap_or_else(|| vec![2, 2]);
    let colours = ifd.bytes(CFA_PATTERN)?;
    let fits = repeat == [2, 2] && colours.len() == 4 && colours.iter().all(|&colour| colour <= 2);
    fits.then(|| [[colours[0], colours[1]], [colours[2], colours[3]]])
}

/// Black levels given red, green, green and blue: one for each colour.
#[expect(clippy::cast_precision_loss, reason = "levels fit in f32")]
fn by_colour(levels: &[u64]) -> Option<[f32; 3]> {
    let [red, green, other, blue] = levels[..] else { return None };
    Some([red as f32, (green + other) as f32 / 2.0, blue as f32])
}

/// Each reading of `count` stored in two bytes in the file's order.
fn words(order: Order, data: &[u8], count: usize) -> Option<Vec<u16>> {
    (data.len() >= count.checked_mul(2)?)
        .then(|| (0..count).map(|index| order.u16(data, index * 2).unwrap_or(0)).collect())
}

/// One strip's bytes: the whole of the sensor data where it is kept in
/// one piece.
fn strip<'a>(bytes: &'a [u8], ifd: &Ifd<'_>) -> Option<&'a [u8]> {
    let start = usize::try_from(ifd.number_at(273, 0)?).ok()?;
    let length = usize::try_from(ifd.number_at(279, 0)?).ok()?;
    bytes.get(start..start.checked_add(length)?)
}

#[cfg(test)]
mod tests;
