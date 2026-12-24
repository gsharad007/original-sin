//! Fujifilm's RAF: not TIFF, but a header that says where the camera's
//! JPEG, a list of facts and the sensor's readings are. The readings have
//! a small TIFF of their own before them, and are kept as they are,
//! packed, or compressed without loss (see `compressed`). Most are seen
//! through the X-Trans filter, given in the list of facts.

use super::super::filter::Pattern;
use super::super::sensor::Readings;
use super::super::tiff::{self, Ifd, Order};
use super::canon::Area;
use super::{Camera, packed, told, words};
use sin_cast::NearestFrom;

mod codes;
mod compressed;
mod lines;
mod strip;

/// Where the header says the three parts are.
const JPEG: usize = 0x54;
const FACTS: usize = 0x5c;
const SENSOR: usize = 0x64;

/// Facts: the shown part's corner and size, height first, and the filter.
const CORNER: u16 = 0x110;
const SIZE: u16 = 0x111;
const FILTER: u16 = 0x131;
/// No list has more facts than this.
const MOST_FACTS: u32 = 1024;

/// Tags of the readings' own TIFF.
const READINGS: u16 = 0xf000;
const WIDTH: u16 = 0xf001;
const HEIGHT: u16 = 0xf002;
const BITS: u16 = 0xf003;
const START: u16 = 0xf007;
const LENGTH: u16 = 0xf008;
const BLACK: u16 = 0xf00a;

pub(super) fn is_raf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"FUJIFILMCCD-RAW")
}

pub(super) fn read(bytes: &[u8]) -> Option<Camera> {
    let facts = Facts::of(part(bytes, FACTS)?)?;
    let pattern = facts.pattern()?;
    let raw = Raw::read(part(bytes, SENSOR)?)?;
    let readings = Readings::new(raw.shape, pattern, raw.samples(&pattern)?)?;
    let (corner, size) = facts.shown()?;
    let readings = readings.cropped(corner, size)?;
    let black = by_place(&raw.black, &pattern);
    Some(Camera { readings, black: told(black), bits: raw.bits })
}

/// How big the part of the sensor to show is.
pub(super) fn size(bytes: &[u8]) -> Option<(usize, usize)> {
    Facts::of(part(bytes, FACTS)?)?.pair(SIZE)
}

/// The camera's own JPEG, whose Exif says how the picture is turned.
pub(super) fn jpeg(bytes: &[u8]) -> Option<&[u8]> {
    part(bytes, JPEG)
}

/// The part whose offset and length the header has at `at`.
fn part(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let word = |at: usize| usize::try_from(Order::Big.u32(bytes, at)?).ok();
    let start = word(at)?;
    bytes.get(start..start.checked_add(word(at + 4)?)?)
}

/// The sensor's part of the file: its readings' bytes, and what its own
/// TIFF says of them.
struct Raw<'a> {
    data: &'a [u8],
    order: Order,
    shape: (usize, usize),
    bits: u32,
    /// The black level at each place of the filter.
    black: Vec<u64>,
}

impl<'a> Raw<'a> {
    fn read(part: &'a [u8]) -> Option<Self> {
        let raw = readings_of(part)?;
        let data = super::part(part, raw.number_at(START, 0)?, raw.number_at(LENGTH, 0)?)?;
        let shape = raw.pair(WIDTH, HEIGHT)?;
        let bits = u32::try_from(number(&raw, BITS)?).ok().filter(|b| (8..=16).contains(b))?;
        let black = raw.numbers(BLACK).unwrap_or_default();
        Some(Self { data, order: raw.order(), shape, bits, black })
    }

    /// The readings, however they are kept.
    fn samples(&self, pattern: &Pattern) -> Option<Vec<u16>> {
        let count = self.shape.0.checked_mul(self.shape.1)?;
        if self.data.len() / 2 >= count {
            words(self.order, self.data, count)
        } else if compressed::is_compressed(self.data) {
            compressed::read(self.data, self.shape, pattern)
        } else {
            packed::low_first(self.data, self.bits, count)
        }
    }
}

/// The directory that says how the readings are kept.
fn readings_of(part: &[u8]) -> Option<Ifd<'_>> {
    let main = tiff::directories(part)?.into_iter().next()?;
    Ifd::read(part, main.order(), number(&main, READINGS)?).map(|(raw, _)| raw)
}

fn number(ifd: &Ifd<'_>, tag: u16) -> Option<usize> {
    usize::try_from(ifd.number_at(tag, 0)?).ok()
}

/// Each colour's black level, from the levels at each place of the filter.
fn by_place(levels: &[u64], pattern: &Pattern) -> Option<[f32; 3]> {
    let known = matches!((levels.len(), pattern.block()), (4, 2) | (36, _));
    known.then(|| [0, 1, 2].map(|colour| mean_of(levels, pattern, colour)))
}

fn mean_of(levels: &[u64], pattern: &Pattern, colour: usize) -> f32 {
    let across = levels.len().isqrt();
    let places = levels.iter().enumerate();
    let own = places.filter(|&(at, _)| pattern.colour(at % across, at / across) == colour);
    let own: Vec<f32> = own.map(|(_, &level)| f32::nearest_from(level)).collect();
    own.iter().sum::<f32>() / f32::nearest_from(own.len())
}

/// A number and its bytes.
type Fact<'a> = (u16, &'a [u8]);

/// The list of facts.
struct Facts<'a>(Vec<Fact<'a>>);

impl<'a> Facts<'a> {
    fn of(list: &'a [u8]) -> Option<Self> {
        let count = Order::Big.u32(list, 0).filter(|&count| count <= MOST_FACTS)?;
        let mut rest = list.get(4..)?;
        let facts = (0..count).map_while(|_| {
            let (fact, after) = fact(rest)?;
            rest = after;
            Some(fact)
        });
        Some(Self(facts.collect()))
    }

    fn get(&self, wanted: u16) -> Option<&'a [u8]> {
        self.0.iter().find(|&&(tag, _)| tag == wanted).map(|&(_, bytes)| bytes)
    }

    /// The part of the sensor to show, by its corner and size.
    fn shown(&self) -> Option<Area> {
        Some((self.pair(CORNER)?, self.pair(SIZE)?))
    }

    /// Two numbers, down then across, turned to across then down.
    fn pair(&self, tag: u16) -> Option<(usize, usize)> {
        let number = |at: usize| Order::Big.u16(self.get(tag)?, at).map(usize::from);
        Some((number(2)?, number(0)?))
    }

    /// The filter: X-Trans, listed from its last place to its first, else
    /// red, green, green and blue.
    fn pattern(&self) -> Option<Pattern> {
        let Some(listed) = self.get(FILTER) else { return Pattern::of(&[0, 1, 1, 2]) };
        let colours: Vec<u8> = listed.iter().rev().copied().collect();
        Pattern::of(&colours)
    }
}

/// The next fact, and what comes after it.
fn fact(list: &[u8]) -> Option<(Fact<'_>, &[u8])> {
    let length = usize::from(Order::Big.u16(list, 2)?);
    let (bytes, after) = list.get(4..)?.split_at_checked(length)?;
    Some(((Order::Big.u16(list, 0)?, bytes), after))
}

#[cfg(test)]
mod tests;
