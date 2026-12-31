//! Nikon's NEF: TIFF whose sub-directory holds the sensor, stored as it is
//! or compressed by Nikon's own scheme. That scheme predicts each reading
//! from the last of its colour in the row (the first two of a row from
//! the row two above), Huffman-codes the difference with one of a few
//! fixed tables, and may pass the result through a curve. The maker note
//! says which table, the first predictions, the curve and the black
//! level.

use sin_cast::SaturatingFrom;

use super::super::bits::Reader;
use super::super::filter::Pattern;
use super::super::ljpeg::Table;
use super::super::sensor::{self, Readings};
use super::super::tiff::{self, Ifd, Order};
use super::{Camera, by_colour, edge, maker_note, packed, strips, words};

const LINEARIZATION: u16 = 0x0096;
const BLACK: u16 = 0x003d;
const COMPRESSED: u64 = 34713;

/// Nikon's Huffman tables: how many codes there are of each length from
/// one bit to sixteen, and what each code stands for, its low four bits
/// the length of the difference and its high four how far it is shifted.
/// In order: 12-bit lossy, the same after the split, 12-bit lossless,
/// then the three again for 14 bits.
const TABLES: [([u8; 16], &[u8]); 6] = [
    (
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0, 0],
        &[5, 4, 3, 6, 2, 7, 1, 0, 8, 9, 11, 10, 12, 0],
    ),
    (
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0, 0],
        &[0x39, 0x5a, 0x38, 0x27, 0x16, 5, 4, 3, 2, 1, 0, 11, 12, 12],
    ),
    ([0, 1, 4, 2, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0], &[5, 4, 6, 3, 7, 2, 8, 1, 9, 0, 10, 11, 12]),
    (
        [0, 1, 4, 3, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0, 0],
        &[5, 6, 4, 7, 8, 3, 9, 2, 1, 0, 10, 11, 12, 13, 14],
    ),
    (
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0],
        &[8, 0x5c, 0x4b, 0x3a, 0x29, 7, 6, 5, 4, 3, 2, 1, 0, 13, 14],
    ),
    (
        [0, 1, 4, 2, 2, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0],
        &[7, 6, 8, 5, 9, 4, 10, 3, 11, 12, 2, 0, 1, 13, 14],
    ),
];

/// Readings past this are no more than the curve's last.
const CURVE: usize = 0x4000;

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let (main, raw, shape) = sensor::main_and_raw(found)?;
    let bits = u32::try_from(raw.number_at(258, 0)?).ok().filter(|b| (12..=16).contains(b))?;
    let note = maker_note(bytes, main).and_then(|(_, note)| note_directory(note));
    let samples = samples(&strips(bytes, raw)?, raw, note.as_ref(), shape, bits)?;
    let readings = Readings::new(shape, Pattern::tagged(raw)?, samples)?;
    let black = (black_of(note.as_ref(), bits), true);
    Some(Camera { readings: edge::trimmed(readings)?, black, bits })
}

/// The black levels the maker note gives, scaled to the readings' bits;
/// where it gives none, the camera took them off already.
fn black_of(note: Option<&Ifd<'_>>, bits: u32) -> [f32; 3] {
    let levels = note.and_then(|note| note.numbers(BLACK)).and_then(|levels| by_colour(&levels));
    let scale = f32::from(1_u16 << (14 - bits.min(14)));
    levels.unwrap_or_default().map(|level| level / scale)
}

/// The readings, stored as they are or compressed as the note says.
fn samples(
    data: &[u8],
    raw: &Ifd<'_>,
    note: Option<&Ifd<'_>>,
    (width, height): (usize, usize),
    bits: u32,
) -> Option<Vec<u16>> {
    let count = width.checked_mul(height)?;
    match raw.number_at(259, 0)? {
        1 if data.len() / 2 >= count => words(raw.order(), data, count),
        1 => packed::plain(data, bits, count),
        // WHY: every reading takes a bit at least
        COMPRESSED if data.len().saturating_mul(8) >= count => {
            Scheme::told(note?, bits)?.decode(data, (width, height))
        }
        _ => None,
    }
}

/// The maker note's directory: after "Nikon", a TIFF header of its own,
/// from which its offsets count.
fn note_directory(note: &[u8]) -> Option<Ifd<'_>> {
    let inner = note.strip_prefix(b"Nikon\0")?.get(4..)?;
    tiff::directories(inner)?.into_iter().next()
}

/// How the readings were compressed: the table, where in the rows it
/// changes, the first predictions and the curve.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Scheme {
    table: usize,
    split: usize,
    first: [[i32; 2]; 2],
    curve: Vec<u16>,
}

impl Scheme {
    fn told(note: &Ifd<'_>, bits: u32) -> Option<Self> {
        Self::of(note.bytes(LINEARIZATION)?, note.order(), bits)
    }

    /// From the maker note's linearisation tag, in the note's order.
    fn of(meta: &[u8], order: Order, bits: u32) -> Option<Self> {
        let (version, minor) = (*meta.first()?, *meta.get(1)?);
        let lossless = version == 0x46;
        let short = |offset: usize| order.u16(meta, offset).map(i32::from);
        let at = start(version, minor);
        let from = |offset: usize| short(at + offset);
        let first = predictors(&from)?;
        let spread = version == 0x44 && minor == 0x20;
        let (curve, changes) = listed_curve(&from, (spread, !lossless), bits)?;
        let split = if changes { split_of(&short)? } else { 0 };
        Some(Self { table: table_for(lossless, bits), split, first, curve })
    }

    /// Every reading, row by row.
    fn decode(&self, data: &[u8], (width, height): (usize, usize)) -> Option<Vec<u16>> {
        let mut table = table(self.table)?;
        let mut bits = Reader::new(data);
        let mut first = self.first;
        let mut out = Vec::with_capacity(width * height);
        for row in 0..height {
            if self.split > 0 && row == self.split {
                table = table_after_split(self.table)?;
            }
            let start = if row % 2 == 0 { &mut first[0] } else { &mut first[1] };
            self.row((&table, &mut bits), start, width, &mut out)?;
        }
        Some(out)
    }

    /// One row's readings, its first two predicted from those two rows up.
    fn row(
        &self,
        (table, bits): (&Table, &mut Reader<'_>),
        first: &mut [i32; 2],
        width: usize,
        out: &mut Vec<u16>,
    ) -> Option<()> {
        let mut last = [0_i32; 2];
        for column in 0..width {
            let difference = difference(table.decode(bits)?, bits);
            let (start, now) = if column % 2 == 0 {
                (&mut first[0], &mut last[0])
            } else {
                (&mut first[1], &mut last[1])
            };
            if column < 2 {
                *start = start.saturating_add(difference);
                *now = *start;
            } else {
                *now = now.saturating_add(difference);
            }
            let at = usize::try_from((*now).clamp(0, 0x3fff)).ok()?;
            out.push(*self.curve.get(at)?);
        }
        Some(())
    }
}

/// The curve the readings pass through: given by points spread evenly
/// (when `spread`, the lossy kind whose table changes part way down), or
/// listed point by point (when `listed`), else straight.
/// Where the predictors and curve start in the metadata.
const fn start(version: u8, minor: u8) -> usize {
    // WHY: some cameras keep the rest further on
    if version == 0x49 || minor == 0x58 { 2112 } else { 2 }
}

/// The first predictors of the two rows, two colours each.
fn predictors(from: &impl Fn(usize) -> Option<i32>) -> Option<[[i32; 2]; 2]> {
    Some([[from(0)?, from(2)?], [from(4)?, from(6)?]])
}

/// The row from which the second Huffman table is used.
fn split_of(short: &impl Fn(usize) -> Option<i32>) -> Option<usize> {
    usize::try_from(short(562)?).ok()
}

/// Which of the four Huffman tables the readings use.
fn table_for(lossless: bool, bits: u32) -> usize {
    usize::from(lossless) * 2 + if bits == 14 { 3 } else { 0 }
}

/// The curve whose point count and points follow the predictors.
fn listed_curve(
    from: &impl Fn(usize) -> Option<i32>,
    how: (bool, bool),
    bits: u32,
) -> Option<(Vec<u16>, bool)> {
    let points = usize::try_from(from(8)?).ok()?;
    curve(how, points, bits, |index| from(10 + index * 2))
}

fn curve(
    (spread, listed): (bool, bool),
    points: usize,
    bits: u32,
    point: impl Fn(usize) -> Option<i32>,
) -> Option<(Vec<u16>, bool)> {
    let most = (1_usize << bits) & 0x7fff;
    let mut curve: Vec<u16> = (0..=u16::MAX).take(CURVE).collect();
    let step = if points > 1 { most / (points - 1) } else { 0 };
    if spread && step > 0 {
        let spread = curve.get_mut(..most.min(CURVE))?;
        interpolate(spread, step, |index| point(index).unwrap_or(0))?;
        return Some((curve, true));
    }
    if listed && points <= CURVE + 1 {
        fill_listed(&mut curve, points, point)?;
    }
    Some((curve, false))
}

/// The first `points` places of the curve, each as listed.
fn fill_listed(
    curve: &mut [u16],
    points: usize,
    point: impl Fn(usize) -> Option<i32>,
) -> Option<()> {
    for (index, slot) in curve.iter_mut().enumerate().take(points) {
        *slot = u16::try_from(point(index)?).ok()?;
    }
    Some(())
}

/// A curve given by points every `step` readings, straight between them.
fn interpolate(curve: &mut [u16], step: usize, point: impl Fn(usize) -> i32) -> Option<()> {
    let whole = i32::try_from(step).ok()?;
    for (index, slot) in curve.iter_mut().enumerate() {
        let (below, past) = (index / step, i32::try_from(index % step).ok()?);
        let value = (point(below) * (whole - past) + point(below + 1) * past) / whole;
        *slot = u16::try_from(value.clamp(0, 65535)).ok()?;
    }
    Some(())
}

fn table(index: usize) -> Option<Table> {
    let (counts, symbols) = TABLES.get(index)?;
    Table::new(counts, symbols)
}

/// Lossy compression changes to the next table part way down.
fn table_after_split(index: usize) -> Option<Table> {
    matches!(index, 0 | 3).then(|| table(index + 1)).flatten()
}

/// One difference: its length less its shift in bits, the shift putting
/// back the low bits as a half step; with the top bit clear it is below
/// nought, as in JPEG.
fn difference(symbol: u8, bits: &mut Reader<'_>) -> i32 {
    let (length, shift) = (symbol & 15, symbol >> 4);
    if length == 0 {
        return 0;
    }
    let kept = i32::saturating_from(bits.bits(u32::from(length.saturating_sub(shift))));
    let mut value = ((kept << 1) + 1) << shift >> 1;
    if value & (1 << (length - 1)) == 0 {
        value -= (1 << length) - i32::from(shift == 0);
    }
    value
}

#[cfg(test)]
mod tests;
