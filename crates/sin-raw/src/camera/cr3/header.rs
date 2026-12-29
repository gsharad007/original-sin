//! What the file says of a picture coded Canon's way: its size, how it is
//! cut into tiles, and, at the start of its data, how long each tile,
//! each of its planes and each of their bands is.

use super::super::super::filter::Pattern;
use super::super::super::sensor::MOST_PIXELS;
use super::super::super::tiff::Order;
use super::plane::{Band, Plane, Tile};
use super::steps::Step;

/// How long a side of a picture or a tile may be.
const SIDES: std::ops::RangeInclusive<usize> = 32..=0x7fff;
/// The most a picture is halved over and over.
const MOST_LEVELS: u32 = 3;
/// The most readings a byte of data may stand for: far more than even a
/// photo taken with the lens cap on needs.
const MOST_IN_A_BYTE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Header {
    /// The picture's size, across and down.
    pub size: (usize, usize),
    /// A tile's; the last ones are as big as is left.
    tile: (usize, usize),
    pub bits: u32,
    pub pattern: Pattern,
    /// How many times each plane is halved to make its smallest band.
    pub levels: u32,
    /// How long the part of the data before the tiles is.
    lengths: usize,
}

impl Header {
    pub(super) fn read(bytes: &[u8]) -> Option<Self> {
        let number = |at: usize| usize::try_from(Order::Big.u32(bytes, at)?).ok();
        let two = |at: usize| Some((number(at)?, number(at + 4)?));
        let (bits, pattern, levels) = coding(*bytes.get(24..)?.first_chunk()?)?;
        let (size, tile, lengths) = (two(8)?, two(16)?, number(28)?);
        let header = Self { size, tile, bits, pattern, levels, lengths };
        header.sound().then_some(header)
    }

    /// Whether every size is one the decoder can take: tiles cut only
    /// between blocks of the filter, and only pictures without loss, as
    /// halved ones reach over into the next tile.
    fn sound(&self) -> bool {
        let sides = [self.size.0, self.size.1, self.tile.0, self.tile.1];
        let whole = self.size.0 <= self.tile.0 && self.size.1 <= self.tile.1;
        sides.into_iter().all(|side| SIDES.contains(&side) && side.is_multiple_of(2))
            && (8..=16).contains(&self.bits)
            && self.levels <= if whole { MOST_LEVELS } else { 0 }
    }

    /// Whether the data can hold so big a picture, so that none is refused
    /// only after room was made for it.
    pub(super) fn fits(&self, data: &[u8]) -> bool {
        let readings = self.size.0.saturating_mul(self.size.1);
        readings <= MOST_PIXELS.min(data.len().saturating_mul(MOST_IN_A_BYTE))
    }

    /// A tile's corner on the sensor, and the size of its planes.
    pub(super) fn part(&self, index: usize) -> ((usize, usize), (usize, usize)) {
        let across = self.size.0.div_ceil(self.tile.0);
        let (left, top) = (index % across * self.tile.0, index / across * self.tile.1);
        let side = |full: usize, from: usize, tile: usize| full.saturating_sub(from).min(tile) / 2;
        ((left, top), (side(self.size.0, left, self.tile.0), side(self.size.1, top, self.tile.1)))
    }

    /// The tiles, each with its planes' bands.
    pub(super) fn tiles<'a>(&self, data: &'a [u8]) -> Option<Vec<Tile<'a>>> {
        let mut places = Places { data, at: self.lengths, next: self.lengths, tiles: Vec::new() };
        let mut rest = data.get(..self.lengths)?;
        while let Some((mark, body, after)) = marked(rest) {
            places.take(mark, body)?;
            rest = after;
        }
        Some(places.tiles)
    }
}

/// The next marked part: its mark, what it holds, and what comes after.
fn marked(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let &[0xff, mark, high, low] = bytes.first_chunk()? else { return None };
    let (body, after) = bytes.get(4..)?.split_at_checked(u16::from_be_bytes([high, low]).into())?;
    Some((mark, body, after))
}

/// The bits of a reading, the filter, and how often each plane is halved.
fn coding([bits, planes, coding]: [u8; 3]) -> Option<(u32, Pattern, u32)> {
    // WHY: three planes are colours, and any may be mixed together: no sensor's
    let sensor = planes >> 4 == 4 && coding >> 4 == 0;
    let pattern = sensor.then(|| pattern(planes & 15))??;
    Some((bits.into(), pattern, u32::from(coding & 15)))
}

/// The colour filter by its number.
fn pattern(number: u8) -> Option<Pattern> {
    let colours = [[0, 1, 1, 2], [1, 0, 2, 1], [1, 2, 0, 1], [2, 1, 1, 0]];
    Pattern::of(colours.get(usize::from(number))?)
}

/// Where each part of the data is, gathered from their lengths.
struct Places<'a> {
    data: &'a [u8],
    /// Where the next band starts, and the next tile.
    at: usize,
    next: usize,
    tiles: Vec<Tile<'a>>,
}

impl<'a> Places<'a> {
    /// Takes in one length: of a tile, a plane or a band, in the older or
    /// the newer way of writing them.
    fn take(&mut self, mark: u8, body: &[u8]) -> Option<()> {
        match mark {
            0x01 | 0x11 => self.tile(body),
            0x02 | 0x12 => self.plane(*body.get(4)?),
            0x03 => self.band(body, older(body)?),
            0x13 => self.band(body, newer(body)?),
            _ => None,
        }
    }

    /// A tile, which may start with a list of steps.
    fn tile(&mut self, body: &[u8]) -> Option<()> {
        let length = |at: usize| usize::try_from(Order::Big.u32(body, at)?).ok();
        self.at = self.next;
        self.next = self.next.checked_add(length(0)?)?;
        let steps = self.part(length(8).unwrap_or(0))?;
        self.at += usize::from(Order::Big.u16(body, 12).unwrap_or(0));
        self.tiles.push(Tile { steps, planes: Vec::new() });
        Some(())
    }

    /// A plane, by its marks. Some readings are kept rounded, which is not
    /// read here.
    fn plane(&mut self, marks: u8) -> Option<()> {
        let plane = Plane { foretold: marks & 8 != 0, bands: Vec::new() };
        let tile = self.tiles.last_mut().filter(|_| marks & 6 == 0)?;
        tile.planes.push(plane);
        Some(())
    }

    /// A band, whose data is so much shorter than its place.
    fn band(&mut self, body: &[u8], (less, step): (usize, Step)) -> Option<()> {
        let part = self.part(usize::try_from(Order::Big.u32(body, 0)?).ok()?)?;
        let data = part.get(..part.len().checked_sub(less)?)?;
        self.tiles.last_mut()?.planes.last_mut()?.bands.push(Band { data, step });
        Some(())
    }

    /// The next so many bytes.
    fn part(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(length)?;
        let part = self.data.get(self.at..end)?;
        self.at = end;
        Some(part)
    }
}

/// The older way: a step of the band's own, which its lines may change.
fn older(body: &[u8]) -> Option<(usize, Step)> {
    let marks = Order::Big.u32(body, 4)?;
    let start = i32::try_from(marks >> 19 & 0xff).ok()?;
    let step = Step::Own { start, changing: marks & 0x0800_0000 != 0 };
    Some((usize::try_from(marks & 0x7_ffff).ok()?, step))
}

/// The newer way: the tile's steps, times and plus a number.
fn newer(body: &[u8]) -> Option<(usize, Step)> {
    let (times, plus) = (Order::Big.u16(body, 6)?, Order::Big.u32(body, 8)?);
    Some((usize::from(Order::Big.u16(body, 12)?), Step::Shared { times: times.into(), plus }))
}

#[cfg(test)]
mod tests;
