//! Pentax's PEF: TIFF whose main directory holds the sensor, its readings
//! as they are, packed, or compressed by Pentax's own scheme. That scheme
//! predicts each reading from the last of its colour in the row (the first
//! two of a row from the row two above) and codes the difference with a
//! table the maker note holds.

use super::super::bits::Reader;
use super::super::sensor::{self, Readings};
use super::super::tiff::{Ifd, Order};
use super::{Camera, by_colour, edge, exif_of, exif_pattern, note_of, packed, strips, told, words};

const BLACK: u16 = 0x0200;
const TABLE: u16 = 0x0220;
const COMPRESSED: u64 = 65535;
/// No code is longer than this.
const LONGEST: u32 = 12;

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let main = found.first()?;
    let (exif, raw) = (exif_of(bytes, main)?, Raw::of(main)?);
    let note = note_of(&exif).and_then(|note| directory(bytes, main.order(), note));
    let samples = raw.samples(&strips(bytes, main)?, note.as_ref())?;
    let readings = edge::trimmed(Readings::new(raw.shape, exif_pattern(&exif)?, samples)?)?;
    let black = note.and_then(|note| by_colour(&note.numbers(BLACK)?));
    Some(Camera { readings, black: told(black), bits: raw.bits })
}

/// The maker note's directory: offsets in it count from its own start, or
/// from the file's in the older kind.
fn directory<'a>(bytes: &'a [u8], order: Order, (at, note): (usize, &'a [u8])) -> Option<Ifd<'a>> {
    let (from, mark, start) = match note.strip_prefix(b"AOC\0") {
        Some(old) => (bytes, old.get(..2)?, at + 6),
        None => (note, note.strip_prefix(b"PENTAX \0")?.get(..2)?, 10),
    };
    Ifd::read(from, order_of(mark).unwrap_or(order), start).map(|(found, _)| found)
}

/// The order of bytes a maker note's mark gives.
const fn order_of(mark: &[u8]) -> Option<Order> {
    match mark {
        b"II" => Some(Order::Little),
        b"MM" => Some(Order::Big),
        _ => None,
    }
}

/// What the main directory says of the readings.
struct Raw<'b, 'a> {
    main: &'b Ifd<'a>,
    bits: u32,
    shape: (usize, usize),
}

impl<'b, 'a> Raw<'b, 'a> {
    fn of(main: &'b Ifd<'a>) -> Option<Self> {
        let bits = u32::try_from(main.number_at(258, 0)?).ok()?;
        Some(Self { main, bits, shape: sensor::shape_of(main)? })
    }

    fn samples(&self, data: &[u8], note: Option<&Ifd<'_>>) -> Option<Vec<u16>> {
        let count = self.shape.0.checked_mul(self.shape.1)?;
        // WHY: every reading takes a bit at least
        let holds = data.len().saturating_mul(8) >= count && self.shape.0.is_multiple_of(2);
        match (self.main.number_at(259, 0)?, self.bits) {
            (1, 16) => words(self.main.order(), data, count),
            (1, 8..16) => packed::read(data, self.bits, count),
            (COMPRESSED, 8..=16) if holds => Table::read(note?)?.decode(data, self.shape),
            _ => None,
        }
    }
}

/// What each start of twelve bits stands for: how long its code is and
/// how many bits the difference after it takes. Those of no code are
/// noughts long.
struct Table(Vec<(u32, u32)>);

impl Table {
    /// From the maker note: after fourteen bytes, where each code starts,
    /// then how long each is.
    fn read(note: &Ifd<'_>) -> Option<Self> {
        let (bytes, order) = (note.bytes(TABLE)?, note.order());
        let count = usize::from(order.u16(bytes, 0)?.wrapping_add(12) & 15);
        let mut table = Self(vec![(0, 0); 1 << LONGEST]);
        for (index, size) in (0..count).zip(0..) {
            let start = usize::from(order.u16(bytes, 14 + index * 2)?);
            table.add(start, (u32::from(*bytes.get(14 + count * 2 + index)?), size))?;
        }
        Some(table)
    }

    fn decode(&self, data: &[u8], shape: (usize, usize)) -> Option<Vec<u16>> {
        Rows { table: self, bits: Reader::new(data), out: Vec::new() }.decode(shape)
    }

    /// Adds a code: its length, and the bits of the differences after it.
    fn add(&mut self, start: usize, code: (u32, u32)) -> Option<()> {
        let span = (1_usize << LONGEST).checked_shr(code.0).filter(|_| code.0 > 0)?;
        self.0.get_mut(start..start + span)?.fill(code);
        Some(())
    }
}

/// Rows being decoded.
struct Rows<'a> {
    table: &'a Table,
    bits: Reader<'a>,
    out: Vec<u16>,
}

impl Rows<'_> {
    fn decode(mut self, (width, height): (usize, usize)) -> Option<Vec<u16>> {
        self.out.reserve(width * height);
        let mut above = [[0_i32; 2]; 2];
        for _ in 0..height {
            // WHY: a row's first two readings go on from those of the row two above
            above = [above[1], self.row(above[0], width)?];
        }
        Some(self.out)
    }

    /// The next row, each reading from the last of its colour; gives its
    /// first two.
    fn row(&mut self, above: [i32; 2], width: usize) -> Option<[i32; 2]> {
        let first = self.differences(above)?;
        let mut last = first;
        for _ in 1..width / 2 {
            last = self.differences(last)?;
        }
        Some(first)
    }

    /// The next two readings, by what they differ from those before.
    fn differences(&mut self, last: [i32; 2]) -> Option<[i32; 2]> {
        let here = [last[0] + self.difference()?, last[1] + self.difference()?];
        self.out.extend([u16::try_from(here[0]).ok()?, u16::try_from(here[1]).ok()?]);
        Some(here)
    }

    /// The next difference: how many bits it takes, then those, below
    /// nought when the first is nought.
    fn difference(&mut self) -> Option<i32> {
        let start = usize::try_from(self.bits.peek(LONGEST)).ok()?;
        let &(length, size) = self.table.0.get(start).filter(|(length, _)| *length > 0)?;
        self.bits.pass(length);
        Some(signed(self.bits.bits(size), size))
    }
}

/// A difference of `size` bits as lossless JPEG writes it.
const fn signed(value: u32, size: u32) -> i32 {
    let low = size > 0 && value >> (size - 1) == 0;
    value.cast_signed() - if low { (1 << size) - 1 } else { 0 }
}

#[cfg(test)]
mod tests;
