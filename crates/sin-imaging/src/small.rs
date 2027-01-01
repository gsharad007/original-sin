//! Baseline JPEGs, the kind cameras and phones write, decoded at a half, a
//! quarter or an eighth of their size.
//!
//! Most of a JPEG is the fine detail of its blocks, which a small picture
//! has no use for. It is passed over here several codes at a time, never
//! worked out. A file with restart markers is read in parts side by side.
//! Whatever is unusual about a file is left to the usual decoder, by
//! giving nothing.

use std::ops::Range;

use image::{DynamicImage, GrayImage, RgbImage};
use rayon::prelude::*;
use sin_raw::coded::{Reader, pieces};

mod blocks;
mod drawn;
mod header;
pub(crate) mod levels;
mod light;
mod planes;

use blocks::Coded;
use header::Header;
use planes::{Layout, Planes, Share};

/// A small picture: its size, and grey or red, green and blue pixels.
pub(crate) struct Small {
    pub size: (u32, u32),
    pub is_grey: bool,
    pub pixels: Vec<u8>,
}

impl Small {
    pub(crate) fn picture(self) -> Option<DynamicImage> {
        let (width, height) = self.size;
        if self.is_grey {
            GrayImage::from_raw(width, height, self.pixels).map(DynamicImage::from)
        } else {
            RgbImage::from_raw(width, height, self.pixels).map(DynamicImage::from)
        }
    }
}

/// The JPEG at the smallest of those sizes at least `side` across or down.
pub(crate) fn decoded(bytes: &[u8], side: u32) -> Option<Small> {
    let header = header::read(bytes)?;
    let layout = Layout::new(&header, side).filter(|layout| layout.may_come_from(header.data))?;
    let coded: Vec<Coded> =
        header.parts.iter().map(|part| Coded::new(part, layout.scale)).collect();
    let mut planes = layout.empty();
    filled(&mut planes, &coded, (&header, &layout))?;
    Some(drawn::drawn(&planes, &header, &layout))
}

/// Works out every block, on every core as far as restart markers let it.
fn filled(
    planes: &mut Planes,
    coded: &[Coded],
    (header, layout): (&Header<'_>, &Layout),
) -> Option<()> {
    let restart = if header.restart == 0 { layout.units() } else { header.restart };
    let pieces = pieces(header.data);
    (pieces.len() == layout.units().div_ceil(restart)).then_some(())?;
    let rows = rows(restart, layout.across);
    let pieces = pieces.par_chunks(rows * layout.across / restart);
    let shares = layout.shared(planes, rows).into_par_iter().zip(pieces);
    shares.map(|(mut share, pieces)| shared(&mut share, coded, (restart, pieces))).collect()
}

/// Reads the pieces of a share, each of `restart` units but for the last.
fn shared(
    share: &mut Share<'_>,
    coded: &[Coded],
    (restart, pieces): (usize, &[Vec<u8>]),
) -> Option<()> {
    let units = share.units();
    (0..units).step_by(restart).zip(pieces).try_for_each(|(first, piece)| {
        read(share, coded, (first..(first + restart).min(units), piece))
    })
}

/// The fewest rows of `across` units that are whole pieces too, so that each
/// share of so many is written on its own.
const fn rows(restart: usize, across: usize) -> usize {
    restart / common(restart, across)
}

/// The greatest number that divides both.
const fn common(one: usize, other: usize) -> usize {
    if other == 0 { one } else { common(other, one % other) }
}

/// Reads the units of one piece into their places.
fn read(
    share: &mut Share<'_>,
    coded: &[Coded],
    (units, piece): (Range<usize>, &[u8]),
) -> Option<()> {
    let (mut bits, mut levels) = (Reader::new(piece), [0_i16; 3]);
    for unit in units {
        for (part, (coded, level)) in coded.iter().zip(&mut levels).enumerate() {
            placed(share, (coded, &mut bits, level), (part, unit))?;
        }
        (!bits.is_past_the_end()).then_some(())?;
    }
    Some(())
}

/// Reads the blocks of one unit's colour into their places.
#[inline]
fn placed(
    share: &mut Share<'_>,
    (coded, bits, level): (&Coded, &mut Reader<'_>, &mut i16),
    (part, unit): (usize, usize),
) -> Option<()> {
    (0..share.blocks(part)).try_for_each(|block| {
        let found = coded.block(bits, level)?;
        share.put((part, unit, block), &found);
        Some(())
    })
}

#[cfg(test)]
mod tests;
