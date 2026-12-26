//! Panasonic's RW2, which Leica's RWL is too: TIFF with tags of its own.
//! The readings lie in blocks of 16 KiB, the second part of each before
//! its first, fourteen readings of a row in every sixteen bytes. Only
//! this, the commonest of Panasonic's ways of keeping them, is read here.

use super::super::filter::Pattern;
use super::super::sensor::Readings;
use super::super::tiff::{self, Ifd};
use super::Camera;
use super::canon::Area;
use rayon::prelude::*;
use sin_cast::NearestFrom;

const WIDTH: u16 = 2;
const HEIGHT: u16 = 3;
const TOP: u16 = 4;
const LEFT: u16 = 5;
const BOTTOM: u16 = 6;
const RIGHT: u16 = 7;
const FILTER: u16 = 9;
const BLACK: [u16; 3] = [28, 29, 30];
const FORMAT: u16 = 45;
const JPEG: u16 = 46;
const START: u16 = 280;
/// What the black tags leave out.
const MORE_BLACK: f32 = 15.0;

/// The bytes of a block, and how many of its last come first in it.
const BLOCK: usize = 0x4000;
const TURN: usize = 0x2008;
/// So many readings are kept in so many bytes.
const GROUP: usize = 14;
const GROUP_BYTES: usize = 16;

/// Whether the bytes are an RW2: TIFF with Panasonic's mark.
pub(super) fn is_rw2(bytes: &[u8]) -> bool {
    bytes.starts_with(b"IIU\0")
}

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let main = found.first().filter(|main| main.number_at(FORMAT, 0) == Some(4))?;
    let shape = main.pair(WIDTH, HEIGHT)?;
    let samples = samples(data_of(bytes, main)?, shape)?;
    let (corner, size) = area(main)?;
    let readings = Readings::new(shape, pattern(main)?, samples)?.cropped(corner, size)?;
    Some(Camera { readings, black: black(main), bits: 12 })
}

/// The file from where the readings start.
fn data_of<'a>(bytes: &'a [u8], main: &Ifd<'_>) -> Option<&'a [u8]> {
    bytes.get(usize::try_from(main.number_at(START, 0)?).ok()?..)
}

/// The part of the sensor to show, by its corner and size.
pub(super) fn area(main: &Ifd<'_>) -> Option<Area> {
    let ((left, top), (right, bottom)) = (main.pair(LEFT, TOP)?, main.pair(RIGHT, BOTTOM)?);
    Some(((left, top), (right.checked_sub(left)?, bottom.checked_sub(top)?)))
}

/// The camera's own JPEG.
pub(super) fn jpeg(bytes: &[u8]) -> Option<&[u8]> {
    tiff::directories(bytes)?.first()?.bytes(JPEG)
}

/// Each colour's black level, if the file gives all three.
fn black(main: &Ifd<'_>) -> ([f32; 3], bool) {
    let levels = BLACK.map(|tag| Some(f32::nearest_from(main.number_at(tag, 0)?) + MORE_BLACK));
    (levels.map(Option::unwrap_or_default), levels.iter().all(Option::is_some))
}

/// The filter by Panasonic's number for it.
fn pattern(main: &Ifd<'_>) -> Option<Pattern> {
    Some(Pattern::Bayer(match main.number_at(FILTER, 0)? {
        1 => [[0, 1], [1, 2]],
        2 => [[1, 0], [2, 1]],
        3 => [[1, 2], [0, 1]],
        4 => [[2, 1], [1, 0]],
        _ => return None,
    }))
}

/// Every reading, row by row. Each group stands on its own, so rows are
/// read side by side.
fn samples(data: &[u8], (width, height): (usize, usize)) -> Option<Vec<u16>> {
    let across = width / GROUP;
    let groups = across.checked_mul(height)?;
    // WHY: a file claiming more readings than its data holds is refused before room is made
    let whole = across > 0 && width.is_multiple_of(GROUP);
    (whole && groups.checked_mul(GROUP_BYTES)? <= data.len() + BLOCK).then_some(())?;
    let row = |y: usize| (0..across).flat_map(move |x| group(bits_of(data, y * across + x)));
    Some((0..height).into_par_iter().flat_map_iter(row).collect())
}

/// The bits of a group, the first read highest.
fn bits_of(data: &[u8], group: usize) -> u128 {
    let at = group * GROUP_BYTES;
    let (block, within) = (at / BLOCK * BLOCK, at % BLOCK);
    let place = |index: usize| block + (within + index + BLOCK - TURN) % BLOCK;
    u128::from_le_bytes(std::array::from_fn(|index| {
        data.get(place(index)).copied().unwrap_or_default()
    }))
}

/// A group's fourteen readings, two colours by turns: three share how far
/// their bits are shifted, but for the first two, which are given whole.
fn group(bits: u128) -> [u16; GROUP] {
    let (mut bits, mut last, mut shift) = (Bits(bits), [Last::default(); 2], 0);
    std::array::from_fn(|index| {
        if index % 3 == 2 {
            shift = 4 >> (3 - bits.take(2));
        }
        last.rotate_left(1);
        last.last_mut().map_or(0, |last| last.next(&mut bits, (shift, index + 2 >= GROUP)))
    })
}

/// The bits of a group still to read, the next highest.
struct Bits(u128);

impl Bits {
    fn take(&mut self, count: u32) -> u32 {
        let value = self.0 >> (128 - count);
        self.0 <<= count;
        u32::try_from(value).unwrap_or_default()
    }
}

/// The last reading of a colour in a group, and whether there was one
/// above nought: until then readings are given in full.
#[derive(Clone, Copy, Default)]
struct Last {
    value: i32,
    seen: bool,
}

impl Last {
    /// The next reading, from its eight bits and how far they are shifted;
    /// the first above nought, or the last of all, has four more.
    fn next(&mut self, bits: &mut Bits, (shift, end): (u32, bool)) -> u16 {
        let read = bits.take(8).cast_signed();
        self.value = match read {
            0 if self.seen || !end => self.value,
            _ if self.seen => self.base(shift) + (read << shift),
            _ => read << 4 | bits.take(4).cast_signed(),
        };
        self.seen |= read > 0;
        u16::try_from(self.value).unwrap_or_default()
    }

    /// What the shifted bits are counted from: as far below the last
    /// reading as half of what they hold, but not below nought.
    const fn base(self, shift: u32) -> i32 {
        let base = self.value - (0x80 << shift);
        if base < 0 || shift == 4 { base & ((1 << shift) - 1) } else { base }
    }
}

#[cfg(test)]
mod tests;
