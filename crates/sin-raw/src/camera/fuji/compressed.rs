//! Fujifilm's compression without loss: the sensor is cut into strips from
//! top to bottom, 768 readings across, each coded on its own (see
//! `strip`), so they are decoded side by side.

use super::super::super::bits::Reader;
use super::super::super::filter::Pattern;
use super::super::super::tiff::Order;
use super::lines::ROWS;
use super::strip::Strip;
use rayon::prelude::*;

/// The header's length, after which come the strips' lengths.
const HEADER: usize = 16;
/// The strips start on so many bytes.
const ALIGNED: usize = 16;
/// The kinds of compression and sensor the header names.
const LOSSLESS: u8 = 1;
const XTRANS: u8 = 16;
/// How the X-Trans filter lies on every sensor whose readings are
/// compressed, as which readings are coded rests on it.
pub(super) const FILTER: Pattern = Pattern::XTrans([
    [1, 1, 0, 1, 1, 2],
    [1, 1, 2, 1, 1, 0],
    [2, 0, 1, 0, 2, 1],
    [1, 1, 2, 1, 1, 0],
    [1, 1, 0, 1, 1, 2],
    [0, 2, 1, 2, 0, 1],
]);

pub(super) fn is_compressed(data: &[u8]) -> bool {
    data.starts_with(b"IS")
}

/// What the header says: the kind of sensor, its readings' bits, its
/// size, and how wide a strip is and how many there are.
struct Header {
    kind: u8,
    bits: u32,
    size: (usize, usize),
    across: usize,
    strips: usize,
}

impl Header {
    fn read(data: &[u8]) -> Option<Self> {
        let short = |at: usize| Order::Big.u16(data, at).map(usize::from);
        let &[_, _, LOSSLESS, kind, bits, ..] = data else { return None };
        let (size, across) = ((short(9)?, short(5)?), short(11)?);
        Some(Self { kind, bits: bits.into(), size, across, strips: usize::from(*data.get(13)?) })
    }

    /// Whether the header is of this sensor, and its strips cover it: each
    /// is whole filters across, so all are seen through the same colours.
    fn fits(&self, shape: (usize, usize), pattern: &Pattern) -> bool {
        let filter = if self.kind == XTRANS { *pattern == FILTER } else { pattern.block() == 2 };
        self.size == shape
            && filter
            && self.across >= ROWS * 2
            && [self.across, shape.1].iter().all(|side| side.is_multiple_of(ROWS))
            && self.strips == shape.0.div_ceil(self.across)
            && (12..=16).contains(&self.bits)
    }
}

pub(super) fn read(data: &[u8], shape: (usize, usize), pattern: &Pattern) -> Option<Vec<u16>> {
    // WHY: every two readings take a bit at least
    let holds = data.len().saturating_mul(16) >= shape.0.checked_mul(shape.1)?;
    let header = Header::read(data).filter(|header| holds && header.fits(shape, pattern))?;
    let strips = pieces(data, header.strips)?.into_par_iter();
    let size = (header.across, header.bits);
    let decode = |piece| Strip::new(Reader::new(piece), size, pattern).rows(shape.1);
    Some(side_by_side(&strips.map(decode).collect::<Vec<_>>(), &header))
}

/// Each strip's bytes.
fn pieces(data: &[u8], strips: usize) -> Option<Vec<&[u8]>> {
    let mut at = HEADER + (strips * 4).next_multiple_of(ALIGNED);
    let piece = |index: usize| {
        let length = usize::try_from(Order::Big.u32(data, HEADER + index * 4)?).ok()?;
        let piece = data.get(at..at.checked_add(length)?)?;
        at += length;
        Some(piece)
    };
    (0..strips).map(piece).collect()
}

/// The strips' rows put together; the last strip is cut where the sensor
/// ends.
fn side_by_side(strips: &[Vec<u16>], header: &Header) -> Vec<u16> {
    let row = |y: usize| {
        let part = y * header.across..(y + 1) * header.across;
        let rows = strips.iter().filter_map(move |strip| strip.get(part.clone()));
        rows.flatten().take(header.size.0).copied()
    };
    (0..header.size.1).into_par_iter().flat_map_iter(row).collect()
}

#[cfg(test)]
mod tests;
