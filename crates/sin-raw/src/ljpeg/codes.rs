//! Huffman codes looked up several bits at a time, and coded data freed
//! of what JPEG puts between its bits.

use std::ops::RangeInclusive;

use memchr::memchr;
use sin_cast::SaturatingFrom;

use crate::bits::Reader;

/// Codes up to this long are found by one look at a table.
const SHORT: u32 = 10;
/// The longest code there can be.
const LONGEST: u32 = 16;

/// One Huffman table, by code length, as in T.81 annex F.
#[derive(Clone, Debug, Default)]
pub struct Table {
    /// The length and symbol of the code that each [`SHORT`] bits begin
    /// with, of no length where it is longer.
    short: Vec<(u8, u8)>,
    /// The largest code of each length, or none.
    largest: [i32; 17],
    /// Where each length's symbols start, less its smallest code.
    offset: [i32; 17],
    symbols: Vec<u8>,
}

impl Table {
    /// The table with `counts[n]` codes of length `n + 1`, standing for
    /// `symbols` in turn.
    #[must_use]
    pub fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let known: usize = counts.iter().map(|&count| usize::from(count)).sum();
        (known <= symbols.len()).then_some(())?;
        let short = Vec::new();
        let mut table = Self { short, largest: [-1; 17], offset: [0; 17], symbols: symbols.into() };
        table.lengths(counts);
        table.short = (0..1 << SHORT).map(|bits| table.begun_with(bits)).collect();
        Some(table)
    }

    /// Works out the codes of each length from how many there are.
    fn lengths(&mut self, counts: &[u8]) {
        let (mut code, mut index) = (0, 0);
        let lengths = self.offset.iter_mut().zip(&mut self.largest).skip(1);
        for ((offset, largest), &count) in lengths.zip(counts) {
            let count = i32::from(count);
            (*offset, *largest) =
                if count > 0 { (index - code, code + count - 1) } else { (0, -1) };
            (code, index) = ((code + count) << 1, index + count);
        }
    }

    /// The short code that these [`SHORT`] bits begin with.
    fn begun_with(&self, bits: u32) -> (u8, u8) {
        let found = self.search(bits << (32 - SHORT), 1..=SHORT);
        found.map_or((0, 0), |(length, symbol)| (u8::saturating_from(length), symbol))
    }

    /// The code of one of these lengths that `ahead` begins with.
    fn search(&self, ahead: u32, mut lengths: RangeInclusive<u32>) -> Option<(u32, u8)> {
        let code = |length: u32| i32::saturating_from(ahead >> (32 - length));
        let at = |length: u32| usize::saturating_from(length);
        let fits =
            |length: u32| self.largest.get(at(length)).is_some_and(|most| code(length) <= *most);
        let length = lengths.find(|&length| fits(length))?;
        let symbol = usize::try_from(code(length) + self.offset.get(at(length))?).ok()?;
        Some((length, *self.symbols.get(symbol)?))
    }

    /// The length and symbol of the code that the 32 bits `ahead` begin
    /// with.
    #[inline]
    #[must_use]
    pub fn first(&self, ahead: u32) -> Option<(u32, u8)> {
        match self.short.get(usize::saturating_from(ahead >> (32 - SHORT)))? {
            (0, _) => self.search(ahead, SHORT + 1..=LONGEST),
            &(length, symbol) => Some((u32::from(length), symbol)),
        }
    }

    /// The next symbol.
    #[inline]
    pub(crate) fn decode(&self, bits: &mut Reader<'_>) -> Option<u8> {
        let (length, symbol) = self.first(bits.ahead())?;
        bits.pass(length);
        Some(symbol)
    }
}

/// The coded data that `data` begins with as plain bits, a piece for each
/// restart marker and one before them, up to the first other marker.
#[must_use]
pub fn pieces(data: &[u8]) -> Vec<Vec<u8>> {
    let (mut pieces, mut piece, mut rest) = (Vec::new(), Vec::with_capacity(data.len()), data);
    while let Some(at) = memchr(0xFF, rest) {
        let next = rest.get(at + 1).copied();
        // WHY: the nought after a byte of all ones is no data, but the byte is
        let kept = at + usize::from(next == Some(0));
        piece.extend_from_slice(rest.get(..kept).unwrap_or_default());
        rest = rest.get(at + 2..).unwrap_or_default();
        match next {
            Some(0) => {}
            Some(0xD0..=0xD7) => pieces.push(std::mem::take(&mut piece)),
            _ => rest = &[],
        }
    }
    piece.extend_from_slice(rest);
    pieces.push(piece);
    pieces
}
