//! Sony's ARW: TIFF whose sub-directory holds the sensor, stored as it
//! is, as lossless JPEG in tiles, or compressed by Sony's own scheme. That
//! scheme packs sixteen readings of one colour (every other one along a
//! row) into sixteen bytes: the highest and lowest of them, where those
//! two are, and seven bits for each of the rest above the lowest, shifted
//! as far as the spread needs. The readings then go through the camera's
//! tone curve, to twelve bits.

use super::super::filter::Pattern;
use super::super::ljpeg;
use super::super::sensor::{self, Readings};
use super::super::tiff::Ifd;
use super::{Camera, by_colour, crop_of, edge, strip, words};
use sin_cast::SaturatingFrom;

const CURVE: u16 = 0x7010;
const BLACK: [u16; 2] = [0x7310, 0x7300];
const COMPRESSED: u64 = 32767;
const LOSSLESS: u64 = 7;
/// What the cameras' blacks are at fourteen bits; not every file says.
const USUAL_BLACK: f32 = 512.0;

pub(super) fn read(bytes: &[u8], found: &[Ifd<'_>]) -> Option<Camera> {
    let (main, raw, shape) = sensor::main_and_raw(found)?;
    let (samples, bits) = samples(bytes, (main, raw), shape)?;
    let readings = Readings::new(shape, Pattern::tagged(raw)?, samples)?;
    let readings = match crop_of(raw) {
        Some((corner, size)) => readings.cropped(corner, size),
        None => edge::trimmed(readings),
    }?;
    Some(Camera { readings, black: (black(main, raw, bits), true), bits })
}

/// The readings and their bits, by how the file keeps them.
fn samples(
    bytes: &[u8],
    (main, raw): (&Ifd<'_>, &Ifd<'_>),
    shape: (usize, usize),
) -> Option<(Vec<u16>, u32)> {
    match (raw.number_at(259, 0)?, raw.number_at(258, 0)?) {
        (COMPRESSED, _) => compressed_of(bytes, (main, raw), shape),
        (1, bits @ (12 | 14)) => Some((plain(bytes, raw, shape)?, bits.try_into().ok()?)),
        (LOSSLESS, _) => tiled(bytes, raw, shape),
        _ => None,
    }
}

/// Readings packed in Sony's lossy blocks, through the tone curve, as
/// twelve bits.
fn compressed_of(
    bytes: &[u8],
    (main, raw): (&Ifd<'_>, &Ifd<'_>),
    shape: (usize, usize),
) -> Option<(Vec<u16>, u32)> {
    let curve = curve(raw.numbers(CURVE).or_else(|| main.numbers(CURVE)).as_deref());
    Some((compressed(strip(bytes, raw)?, shape, &curve)?, 12))
}

/// Readings kept whole, one word each.
fn plain(bytes: &[u8], raw: &Ifd<'_>, (width, height): (usize, usize)) -> Option<Vec<u16>> {
    words(raw.order(), strip(bytes, raw)?, width.checked_mul(height)?)
}

/// The black level of each colour, from either directory, else the usual
/// one; the cameras give them at fourteen bits.
fn black(main: &Ifd<'_>, raw: &Ifd<'_>, bits: u32) -> [f32; 3] {
    let scale = f32::from(1_u16 << (14 - bits.min(14)));
    BLACK
        .iter()
        .find_map(|&tag| raw.numbers(tag).or_else(|| main.numbers(tag)))
        .and_then(|levels| by_colour(&levels))
        .unwrap_or([USUAL_BLACK; 3])
        .map(|level| level / scale)
}

/// The camera's curve from its compressed readings, at twice their
/// number, to four times the reading: straight between four points, each
/// piece twice as steep as the one before.
fn curve(points: Option<&[u64]>) -> Vec<u16> {
    let mut ends = [0_usize, 0, 0, 0, 0, 4095];
    if let Some(points) = points.filter(|points| points.len() == 4) {
        for (end, &point) in ends[1..5].iter_mut().zip(points) {
            *end = usize::try_from(point >> 2 & 0xfff).unwrap_or(0);
        }
    }
    let mut curve = vec![0_u16; 0x4001];
    for (piece, pair) in ends.windows(2).enumerate() {
        let (from, to) =
            (pair.first().map_or(0, |&end| end + 1), pair.last().map_or(0, |&end| end));
        let mut level =
            from.checked_sub(1).and_then(|before| curve.get(before)).copied().unwrap_or(0);
        for slot in curve.iter_mut().take(to.min(0x4000) + 1).skip(from) {
            level = level.saturating_add(1 << piece);
            *slot = level;
        }
    }
    curve
}

/// Readings compressed by Sony's scheme: a byte a reading, each row in
/// blocks of sixteen bytes, two blocks for each thirty-two readings.
fn compressed(data: &[u8], (width, height): (usize, usize), curve: &[u16]) -> Option<Vec<u16>> {
    if data.len() < width.checked_mul(height)? {
        return None;
    }
    let mut out = vec![0_u16; width * height];
    for (row, line) in data.chunks_exact(width).take(height).enumerate() {
        let target = out.get_mut(row * width..(row + 1) * width)?;
        for (group, pair) in line.as_chunks::<32>().0.iter().enumerate() {
            for (side, block) in pair.as_chunks::<16>().0.iter().enumerate() {
                put_block((target, group * 32 + side), block, curve);
            }
        }
    }
    Some(out)
}

/// Writes one block's levels through `curve`, every other column from
/// `first`.
fn put_block((target, first): (&mut [u16], usize), block: &[u8; 16], curve: &[u16]) {
    for (index, value) in block_values(block).into_iter().enumerate() {
        let level = usize::from(value) << 1;
        if let Some(slot) = target.get_mut(first + index * 2) {
            *slot = curve.get(level).copied().unwrap_or(u16::MAX) >> 2;
        }
    }
}

/// The sixteen readings of one block, eleven bits each.
fn block_values(block: &[u8; 16]) -> [u16; 16] {
    let word =
        |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| *block.get(at + k).unwrap_or(&0)));
    let head = word(0);
    let (high, low) = (head & 0x7ff, head >> 11 & 0x7ff);
    let (at_high, at_low) =
        (usize::saturating_from(head >> 22 & 15), usize::saturating_from(head >> 26 & 15));
    let shift = (0..4).find(|&shift| 0x80 << shift > high.saturating_sub(low)).unwrap_or(4);
    let mut bit = 30;
    std::array::from_fn(|index| match index {
        _ if index == at_high => clipped(high),
        _ if index == at_low => clipped(low),
        _ => {
            let value = (seven_bits(block, bit) << shift) + low;
            bit += 7;
            clipped(value)
        }
    })
}

/// The seven bits of the block from bit `bit` on, little-endian.
fn seven_bits(block: &[u8; 16], bit: usize) -> u32 {
    let byte = |at: usize| u32::from(*block.get(at).unwrap_or(&0));
    (byte(bit / 8) | byte(bit / 8 + 1) << 8) >> (bit % 8) & 0x7f
}

/// A level, kept to 11 bits.
fn clipped(value: u32) -> u16 {
    u16::try_from(value.min(0x7ff)).unwrap_or(0x7ff)
}

/// Readings stored as lossless JPEG in tiles, each pixel of the JPEG a
/// 2 by 2 block of the sensor, and their bits.
fn tiled(bytes: &[u8], raw: &Ifd<'_>, (width, height): (usize, usize)) -> Option<(Vec<u16>, u32)> {
    let size = |tag: u16| usize::try_from(raw.number_at(tag, 0)?).ok().filter(|&v| v > 0);
    let (wide, long) = (size(322)?, size(323)?);
    let across = width.div_ceil(wide);
    let mut out = vec![0_u16; width * height];
    let mut bits = 14;
    for (index, tile) in tile_bytes(bytes, raw)?.into_iter().enumerate() {
        let decoded = ljpeg::decode(tile).filter(|decoded| decoded.components == 4)?;
        bits = u32::from(decoded.precision);
        let corner = (index % across * wide, index / across * long);
        place((&mut out, (width, height)), &decoded, corner);
    }
    Some((out, bits))
}

/// The bytes of each tile, in order; none if one lies outside the file.
fn tile_bytes<'a>(bytes: &'a [u8], raw: &Ifd<'_>) -> Option<Vec<&'a [u8]>> {
    let (offsets, counts) = (raw.numbers(324)?, raw.numbers(325)?);
    let tile = |(offset, count): (u64, u64)| {
        let start = usize::try_from(offset).ok()?;
        bytes.get(start..start.checked_add(usize::try_from(count).ok()?)?)
    };
    offsets.into_iter().zip(counts).map(tile).collect()
}

/// One tile's readings put in place, as much of it as lies on the sensor.
fn place(
    (out, (width, height)): (&mut [u16], (usize, usize)),
    decoded: &ljpeg::Decoded,
    (left, top): (usize, usize),
) {
    for (at, block) in decoded.samples.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (left + at % decoded.width * 2, top + at / decoded.width * 2);
        for (k, &value) in block.iter().enumerate() {
            let (x, y) = (x + k % 2, y + k / 2);
            if let Some(slot) = out.get_mut(y * width + x).filter(|_| x < width && y < height) {
                *slot = value;
            }
        }
    }
}

#[cfg(test)]
mod tests;
