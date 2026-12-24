//! Olympus and OM System's ORF: TIFF whose main directory holds the
//! sensor, its readings as they are, packed, or compressed (see
//! `compressed`). The maker note says how much of the sensor the picture
//! shows and what the black level is.

use super::super::sensor::{self, Readings};
use super::super::tiff::{Ifd, Order};
use super::{Camera, by_colour, exif_of, exif_pattern, note_of, packed, strip, told, words};

mod compressed;

const STRIPS: u16 = 273;
/// Compact cameras start each half of the readings on so many bytes.
const BLOCK: usize = 2048;

const PROCESSING: u16 = 0x2040;
const BLACK: u16 = 0x0600;
const LEFT: u16 = 0x0612;
const TOP: u16 = 0x0613;
const WIDTH: u16 = 0x0614;
const HEIGHT: u16 = 0x0615;

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let main = found.first()?;
    let (exif, shape) = (exif_of(bytes, main)?, sensor::shape_of(main)?);
    let readings = Readings::new(shape, exif_pattern(&exif)?, samples(bytes, main, shape)?)?;
    let note = note_of(&exif).and_then(|(_, note)| processing(note));
    let black = note.as_ref().and_then(|note| by_colour(&note.numbers(BLACK)?));
    let (corner, size) = note.as_ref().and_then(shown).unwrap_or(((0, 0), shape));
    let readings = readings.cropped(corner, size)?;
    Some(Camera { readings, black: told(black), bits: 12 })
}

/// The readings, kept in one of four ways: compact cameras have a way of
/// their own, with many strips.
fn samples(bytes: &[u8], main: &Ifd<'_>, shape: (usize, usize)) -> Option<Vec<u16>> {
    let starts = main.numbers(STRIPS)?;
    if starts.len() > 1 {
        let start = usize::try_from(*starts.first()?).ok()?;
        return interlaced(bytes.get(start..)?, shape);
    }
    in_one(main.order(), strip(bytes, main)?, shape)
}

/// The readings from one strip, whose length tells how they are kept.
fn in_one(order: Order, data: &[u8], shape: (usize, usize)) -> Option<Vec<u16>> {
    let count = shape.0.checked_mul(shape.1)?;
    if data.len() / 2 >= count {
        words(order, data, count)
    } else if data.len() / 3 >= count.div_ceil(2) {
        packed::read(data, 12, count)
    } else {
        compressed::read(data, shape)
    }
}

/// Twelve bits each, every other row first and then the rows between,
/// which start at the next whole block of the file.
fn interlaced(data: &[u8], (width, height): (usize, usize)) -> Option<Vec<u16>> {
    let first = height.div_ceil(2);
    let next = (width * first * 3 / 2).next_multiple_of(BLOCK);
    let even = packed::plain(data, 12, width * first)?;
    let odd = packed::plain(data.get(next..)?, 12, width * (height - first))?;
    let mut odd = odd.chunks(width);
    let rows = even.chunks(width).flat_map(|row| [Some(row), odd.next()]);
    Some(rows.flatten().flatten().copied().collect())
}

/// The maker note's directory on how the picture was made.
fn processing(note: &[u8]) -> Option<Ifd<'_>> {
    let marks: [(&[u8], usize); 2] = [(b"OLYMPUS\0II", 12), (b"OM SYSTEM\0", 16)];
    let (_, at) = marks.into_iter().find(|(mark, _)| note.starts_with(mark))?;
    let (main, _) = Ifd::read(note, Order::Little, at)?;
    let number = main.numbers(PROCESSING).filter(|numbers| numbers.len() == 1);
    let only = number.and_then(|numbers| usize::try_from(*numbers.first()?).ok());
    Ifd::read(note, Order::Little, only.or_else(|| main.offset(PROCESSING))?)
        .map(|(found, _)| found)
}

/// The corner and size of the part of the sensor the picture shows.
fn shown(note: &Ifd<'_>) -> Option<((usize, usize), (usize, usize))> {
    let number = |tag: u16| usize::try_from(note.number_at(tag, 0)?).ok();
    Some(((number(LEFT)?, number(TOP)?), (number(WIDTH)?, number(HEIGHT)?)))
}

#[cfg(test)]
mod tests;
