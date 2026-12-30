//! Pictures worked on a tile at a time.
//!
//! A tile and all a tool needs beside it fit in the processor's own
//! memory, so that a dozen tools over one picture read and write the
//! computer's memory once and not a dozen times. Each tile is worked with
//! as much round it as the tools reach, and comes out as it would from
//! the whole picture.

use image::{ImageBuffer, Pixel, Rgba};
use rayon::prelude::*;
use sin_cast::{NearestFrom, SaturatingFrom};

use super::Level;

/// The size of a tile.
const SIDES: (u32, u32) = (512, 256);

/// Where part of a picture lies on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    /// The column and row of its top-left pixel.
    pub corner: (u32, u32),
    /// Its width and height.
    pub size: (u32, u32),
}

impl Part {
    /// All of a picture of this size.
    #[must_use]
    pub const fn all(size: (u32, u32)) -> Self {
        Self { corner: (0, 0), size }
    }

    /// Whether all of the other part is in this one.
    #[must_use]
    pub fn holds(self, other: Self) -> bool {
        let ends = |part: Self| (part.corner.0 + part.size.0, part.corner.1 + part.size.1);
        let (here, there) = (ends(self), ends(other));
        self.corner.0 <= other.corner.0
            && self.corner.1 <= other.corner.1
            && there.0 <= here.0
            && there.1 <= here.1
    }

    /// As much of this part as lies on a picture of this size.
    pub(super) fn within(self, whole: (u32, u32)) -> Self {
        let corner = (self.corner.0.min(whole.0), self.corner.1.min(whole.1));
        let size = (self.size.0.min(whole.0 - corner.0), self.size.1.min(whole.1 - corner.1));
        Self { corner, size }
    }

    /// This part with `margin` more round it, as far as there is any. It
    /// begins on an even column and row, so that tools which take pixels in
    /// pairs pair the same ones whichever tile they are in.
    pub(super) fn grown(self, margin: u32, whole: (u32, u32)) -> Self {
        let low = |at: u32| at.saturating_sub(margin) / 2 * 2;
        let high = |at: u32, size: u32| (at + size + margin).next_multiple_of(2);
        let corner = (low(self.corner.0), low(self.corner.1));
        let end = (high(self.corner.0, self.size.0), high(self.corner.1, self.size.1));
        Self { corner, size: (end.0 - corner.0, end.1 - corner.1) }.within(whole)
    }
}

/// A row of a tile's red, green and blue.
pub(super) type Row<'a> = [&'a mut [f32]; 3];

/// Some of a picture and where on it that lies: a plane of levels from 0 to
/// 255, with fractions, for each colour.
pub(super) struct Tile {
    pub(super) rgb: [Vec<f32>; 3],
    /// What hides the pixels, in a picture that can be seen through.
    alpha: Option<Vec<f32>>,
    pub(super) part: Part,
    /// The size of the picture it is part of.
    pub(super) whole: (u32, u32),
}

impl Tile {
    /// The tile of a picture of `whole` pixels whose rows `fill` makes.
    pub(super) fn filled(
        (part, whole): (Part, (u32, u32)),
        is_clear: bool,
        mut fill: impl FnMut(u32, &mut [[f32; 4]]),
    ) -> Self {
        let width = usize::saturating_from(part.size.0);
        let plane = || Vec::with_capacity(pixels_in(part.size));
        let (mut rgb, mut alpha) = ([plane(), plane(), plane()], is_clear.then(plane));
        let mut row = vec![[0.0; 4]; width];
        for y in 0..part.size.1 {
            fill(part.corner.1 + y, &mut row);
            for (plane, channel) in rgb.iter_mut().chain(&mut alpha).zip(0..) {
                let level = |pixel: &[f32; 4]| pixel.get(channel).copied().unwrap_or_default();
                plane.extend(row.iter().map(level));
            }
        }
        Self { rgb, alpha, part, whole }
    }

    pub(super) fn width(&self) -> usize {
        usize::saturating_from(self.part.size.0).max(1)
    }

    /// Its rows, from the top.
    pub(super) fn rows(&mut self) -> impl Iterator<Item = Row<'_>> {
        let width = self.width();
        let [red, green, blue] = self.rgb.each_mut().map(|plane| plane.chunks_mut(width));
        red.zip(green).zip(blue).map(|((red, green), blue)| [red, green, blue])
    }

    /// Changes every colour, knowing where the middle of its pixel is on
    /// the picture.
    pub(super) fn each(&mut self, change: impl Fn((f32, f32), [f32; 3]) -> [f32; 3]) {
        let (columns, top) = (self.columns(), self.part.corner.1);
        for (row, y) in self.rows().zip(top..) {
            let y = f32::nearest_from(y) + 0.5;
            recoloured(row, (&columns, []), |x, rgb, []| change((x, y), rgb));
        }
    }

    /// How far across the picture the middle of each column is.
    pub(super) fn columns(&self) -> Vec<f32> {
        let (left, width) = (self.part.corner.0, self.part.size.0);
        (left..left + width).map(|x| f32::nearest_from(x) + 0.5).collect()
    }

    /// Writes the part `inner` of the same picture, which it holds, into
    /// these rows, rounded to their channels.
    fn write<L: Level>(&self, inner: Part, rows: Vec<&mut [[L; 4]]>) {
        let skipped = |at: u32, from: u32| usize::saturating_from(at.saturating_sub(from));
        let left = skipped(inner.corner.0, self.part.corner.0);
        let top = skipped(inner.corner.1, self.part.corner.1);
        for (out, y) in rows.into_iter().zip(top..) {
            let from = y * self.width() + left;
            let of = |plane: &'_ Vec<f32>| from.min(plane.len());
            let [red, green, blue] =
                self.rgb.each_ref().map(|plane| plane.get(of(plane)..).unwrap_or_default());
            for (((slot, red), green), blue) in out.iter_mut().zip(red).zip(green).zip(blue) {
                *slot = [L::of(*red), L::of(*green), L::of(*blue), L::of(255.0)];
            }
            let alpha =
                self.alpha.as_deref().and_then(|alpha| alpha.get(from..)).unwrap_or_default();
            out.iter_mut().zip(alpha).for_each(|(slot, alpha)| slot[3] = L::of(*alpha));
        }
    }
}

/// A level held between black and white.
#[inline]
pub(super) const fn held(level: f32) -> f32 {
    level.clamp(0.0, 255.0)
}

/// Pixels changed together.
const LANES: usize = 16;

/// Changes each colour of a row, given its place in `columns` and the
/// values beside it on other lines.
// WHY: a few pixels are taken out, changed and put back, which lets the compiler change them all at once
#[expect(
    clippy::indexing_slicing,
    reason = "every array holds LANES values, and the lane runs below that"
)]
pub(super) fn recoloured<const N: usize>(
    row: Row<'_>,
    (columns, beside): (&[f32], [&[f32]; N]),
    change: impl Fn(f32, [f32; 3], [f32; N]) -> [f32; 3],
) {
    let [red, green, blue] = row;
    for from in (0..columns.len()).step_by(LANES) {
        let places = taken(columns, from);
        let values = turned(beside.map(|line| taken(line, from)));
        let mut lanes = [taken(red, from), taken(green, from), taken(blue, from)];
        for lane in 0..LANES {
            let rgb = [lanes[0][lane], lanes[1][lane], lanes[2][lane]];
            [lanes[0][lane], lanes[1][lane], lanes[2][lane]] =
                change(places[lane], rgb, values[lane]);
        }
        put(red, from, &lanes[0]);
        put(green, from, &lanes[1]);
        put(blue, from, &lanes[2]);
    }
}

/// The values of some lines, those at one place on them together.
#[inline]
#[expect(clippy::indexing_slicing, reason = "both indexes run below the arrays' lengths")]
fn turned<const N: usize>(lines: [[f32; LANES]; N]) -> [[f32; N]; LANES] {
    let mut places = [[0.0; N]; LANES];
    for at in 0..N * LANES {
        places[at % LANES][at / LANES] = lines[at / LANES][at % LANES];
    }
    places
}

/// The values of a line from `from` on, nought past its end.
fn taken(line: &[f32], from: usize) -> [f32; LANES] {
    let rest = line.get(from..).unwrap_or_default();
    rest.first_chunk().copied().unwrap_or_else(|| {
        let mut lanes = [0.0; LANES];
        lanes.iter_mut().zip(rest).for_each(|(lane, value)| *lane = *value);
        lanes
    })
}

/// Values put back into a line where they were taken from.
fn put(line: &mut [f32], from: usize, lanes: &[f32; LANES]) {
    let rest = line.get_mut(from..).unwrap_or_default();
    if let Some(all) = rest.first_chunk_mut() {
        *all = *lanes;
    } else {
        rest.iter_mut().zip(lanes).for_each(|(value, lane)| *value = *lane);
    }
}

/// The part of a picture that `draw` makes tile by tile, on every core.
pub(super) fn assembled<L: Level>(
    part: Part,
    draw: impl Fn(Part) -> Tile + Sync,
) -> ImageBuffer<Rgba<L>, Vec<L>>
where
    Rgba<L>: Pixel<Subpixel = L>,
{
    let mut out = ImageBuffer::new(part.size.0, part.size.1);
    let tiles = split(out.as_chunks_mut::<4>().0, part);
    tiles.into_par_iter().for_each(|(part, rows)| draw(part).write(part, rows));
    out
}

/// A tile's place, and its share of each row it lies on.
type Share<'a, P> = (Part, Vec<&'a mut [P]>);

/// The pixels of `part` shared out among its tiles.
fn split<P>(pixels: &mut [P], part: Part) -> Vec<Share<'_, P>> {
    let width = usize::saturating_from(part.size.0).max(1);
    let bands = pixels.chunks_mut(pixels_in((part.size.0, SIDES.1)).max(1));
    let bands = bands.zip(starts(part.corner.1, SIDES.1));
    bands.flat_map(|(rows, top)| band(rows, width, (part.corner.0, top))).collect()
}

/// The tiles of one band of rows, whose first pixel is at `corner`.
fn band<P>(rows: &mut [P], width: usize, corner: (u32, u32)) -> Vec<Share<'_, P>> {
    let across = usize::saturating_from(SIDES.0);
    let mut shares: Vec<Vec<&mut [P]>> = (0..width.div_ceil(across)).map(|_| Vec::new()).collect();
    for row in rows.chunks_mut(width) {
        shares.iter_mut().zip(row.chunks_mut(across)).for_each(|(share, piece)| share.push(piece));
    }
    let starts = starts(corner.0, SIDES.0);
    shares.into_iter().zip(starts).map(|(share, left)| placed(share, (left, corner.1))).collect()
}

fn placed<P>(share: Vec<&mut [P]>, corner: (u32, u32)) -> Share<'_, P> {
    let across = share.first().map_or(0, |row| row.len());
    let size = (u32::saturating_from(across), u32::saturating_from(share.len()));
    (Part { corner, size }, share)
}

fn pixels_in((width, height): (u32, u32)) -> usize {
    usize::saturating_from(width) * usize::saturating_from(height)
}

/// Where tiles `side` long begin, the first at `from`.
fn starts(from: u32, side: u32) -> impl Iterator<Item = u32> {
    (from..).step_by(usize::saturating_from(side))
}

#[cfg(test)]
mod tests;
