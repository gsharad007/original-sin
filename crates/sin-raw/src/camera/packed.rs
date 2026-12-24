//! Readings packed end to end with no bits between them.

use super::super::bits::Reader;

/// `count` readings of `bits` bits each, the highest first, or none when
/// the data is too short for them.
pub(super) fn plain(data: &[u8], bits: u32, count: usize) -> Option<Vec<u16>> {
    let needed = count.checked_mul(usize::try_from(bits).ok()?)?.div_ceil(8);
    if data.len() < needed {
        return None;
    }
    let mut reader = Reader::new(data);
    Some((0..count).map(|_| u16::try_from(reader.bits(bits)).unwrap_or(u16::MAX)).collect())
}

/// The same, kept in words of four bytes, the lowest byte of each first.
pub(super) fn read(data: &[u8], bits: u32, count: usize) -> Option<Vec<u16>> {
    plain(&turned(data), bits, count)
}

/// The same, the lowest bits first.
pub(super) fn low_first(data: &[u8], bits: u32, count: usize) -> Option<Vec<u16>> {
    let bits = usize::try_from(bits).ok()?;
    if data.len() < count.checked_mul(bits)?.div_ceil(8) {
        return None;
    }
    let mask = u32::from(u16::MAX) >> (16 - bits);
    let reading = |at: usize| u16::try_from(three(data, at / 8) >> (at % 8) & mask).unwrap_or(0);
    Some((0..count).map(|index| reading(index * bits)).collect())
}

/// Three bytes from `at`, the lowest first.
fn three(data: &[u8], at: usize) -> u32 {
    let bytes = data.iter().skip(at).take(3).rev();
    bytes.fold(0, |sum, &byte| sum << 8 | u32::from(byte))
}

/// The bytes of each word of four, the highest first.
fn turned(data: &[u8]) -> Vec<u8> {
    let (words, rest) = data.as_chunks::<4>();
    let turned = words.iter().flat_map(|&[a, b, c, d]| [d, c, b, a]);
    turned.chain(rest.iter().rev().copied()).collect()
}

#[cfg(test)]
mod tests;
