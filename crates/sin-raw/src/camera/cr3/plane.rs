//! A picture's planes: one for each place of the colour filter, decoded
//! band by band, put together, and laid back in their places.

use rayon::prelude::*;

use super::super::super::filter::Pattern;
use super::codes::{Codes, Limits};
use super::header::Header;
use super::lines::{Kind, Lines};
use super::steps::{Step, Stepped, Steps};
use super::wavelet;

/// The bands' codes.
pub(super) const LIMITS: Limits = Limits { noughts: 41, whole: 21, size: 15 };
/// The places of the filter's block.
const PLACES: [(usize, usize); 4] = [(0, 0), (1, 0), (0, 1), (1, 1)];

/// Across, then down.
type Size = (usize, usize);

/// A band's data, and how coarsely its numbers were kept.
#[derive(Clone, Copy)]
pub(super) struct Band<'a> {
    pub data: &'a [u8],
    pub step: Step,
}

/// A plane: whether its smallest band is foretold from its neighbours,
/// and its bands, that one first, then for each level what is finer
/// across, down and both ways.
pub(super) struct Plane<'a> {
    pub foretold: bool,
    pub bands: Vec<Band<'a>>,
}

/// A tile: its steps, and its planes.
pub(super) struct Tile<'a> {
    pub steps: &'a [u8],
    pub planes: Vec<Plane<'a>>,
}

/// The sensor's readings, if every tile and band is there.
pub(super) fn samples(tiles: &[Tile<'_>], header: &Header) -> Option<Vec<u16>> {
    let pieces = tiles.par_iter().enumerate().flat_map(|(index, tile)| tile.pieces(index, header));
    let pieces: Vec<Piece> = pieces.collect();
    let mut out = vec![0; header.size.0 * header.size.1];
    let rows = out.par_chunks_mut(header.size.0).enumerate();
    rows.for_each(|(y, row)| pieces.iter().for_each(|piece| piece.lay(y, row)));
    let laid: usize = pieces.iter().map(|piece| piece.readings.len()).sum();
    (laid == out.len()).then_some(out)
}

impl Tile<'_> {
    /// What the tile's planes hold, of those that are whole.
    fn pieces(&self, index: usize, header: &Header) -> Vec<Piece> {
        let ((left, top), size) = header.part(index);
        let steps = Steps::read(self.steps, size, header.levels);
        let sizes = sizes(size, header.levels);
        let piece = |(plane, (x, y)): (&Plane<'_>, (usize, usize))| {
            let readings = plane.readings(&sizes, (steps.as_ref(), header.bits))?;
            Some(Piece { corner: (left + x, top + y), wide: size.0, readings })
        };
        self.planes.par_iter().zip(places(&header.pattern)).filter_map(piece).collect()
    }
}

/// Where the planes' readings lie in the filter's block: red, the greens
/// from the top, and blue.
fn places(pattern: &Pattern) -> Vec<(usize, usize)> {
    let mut places = PLACES.to_vec();
    places.sort_by_key(|&(x, y)| pattern.colour(x, y));
    places
}

/// The sizes a plane takes as it is put together, the smallest first.
fn sizes(size: Size, levels: u32) -> Vec<Size> {
    let halved = |by: u32| (size.0.div_ceil(1 << by), size.1.div_ceil(1 << by));
    (0..=levels).rev().map(halved).collect()
}

impl Plane<'_> {
    /// The plane's readings: its numbers count from the middle of what so
    /// many bits hold.
    fn readings(&self, sizes: &[Size], (steps, bits): (Option<&Steps>, u32)) -> Option<Vec<u16>> {
        let reading =
            |number: i32| number.saturating_add(1 << (bits - 1)).clamp(0, (1 << bits) - 1);
        let numbers = self.numbers(sizes, steps)?;
        Some(
            numbers.into_iter().map(|number| u16::try_from(reading(number)).unwrap_or(0)).collect(),
        )
    }

    /// The plane put together from its bands, if they are all there.
    fn numbers(&self, sizes: &[Size], steps: Option<&Steps>) -> Option<Vec<i32>> {
        let shapes = self.shapes(sizes);
        let bands = self.bands.par_iter().zip(&shapes);
        let mut bands: Vec<_> = bands.map(|(band, shape)| band.numbers(shape, steps)).collect();
        (bands.len() == shapes.len()).then_some(())?;
        let finer = bands.split_off(1);
        let levels = finer.as_chunks::<3>().0.iter().zip(sizes.iter().skip(1));
        Some(levels.fold(bands.pop()?, |low, (finer, size)| wavelet::joined(size.0, &low, finer)))
    }

    fn shapes(&self, sizes: &[Size]) -> Vec<Shape> {
        let kind = if self.foretold { Kind::Foretold } else { Kind::Plain };
        let smallest = sizes.iter().take(1).map(|&size| Shape { kind, level: 0, size });
        let levels = sizes.iter().zip(sizes.iter().skip(1)).enumerate();
        smallest.chain(levels.flat_map(|(level, (&low, &full))| finer(level, low, full))).collect()
    }
}

/// How a band's numbers lie.
struct Shape {
    kind: Kind,
    level: usize,
    size: Size,
}

/// The three bands that make `full` of a plane of the size `low`.
fn finer(level: usize, low: Size, full: Size) -> [Shape; 3] {
    let (wide, tall) = (full.0 - low.0, full.1 - low.1);
    [(wide, low.1), (low.0, tall), (wide, tall)].map(|size| Shape {
        kind: Kind::Plain,
        level,
        size,
    })
}

impl Band<'_> {
    /// The band's numbers; one with no data is all noughts.
    fn numbers(&self, shape: &Shape, steps: Option<&Steps>) -> Vec<i32> {
        let mut out = vec![0; shape.size.0 * shape.size.1];
        if !self.data.is_empty() {
            let steps = Stepped::new(self.step, steps.map(|steps| (steps, shape.level)));
            self.fill(&mut out, (shape, steps));
        }
        out
    }

    fn fill(&self, out: &mut [i32], (shape, mut steps): (&Shape, Stepped<'_>)) {
        let width = shape.size.0;
        let mut lines = Lines::new(Codes::new(self.data), LIMITS, (shape.kind, width));
        for (y, row) in out.chunks_mut(width).enumerate() {
            steps.change(&mut lines.codes.bits);
            row.copy_from_slice(lines.next());
            steps.times(y, row);
        }
    }
}

/// A tile's part of one plane, whose readings start at a corner of the
/// sensor and are every other one from there.
struct Piece {
    corner: (usize, usize),
    wide: usize,
    readings: Vec<u16>,
}

impl Piece {
    /// Lays the readings of row `y`, if there are any.
    fn lay(&self, y: usize, row: &mut [u16]) {
        let down = y.checked_sub(self.corner.1).filter(|down| down.is_multiple_of(2));
        let line = down.and_then(|down| self.readings.chunks(self.wide).nth(down / 2));
        let slots = row.iter_mut().skip(self.corner.0).step_by(2);
        slots.zip(line.unwrap_or_default()).for_each(|(slot, &reading)| *slot = reading);
    }
}

#[cfg(test)]
mod tests;
