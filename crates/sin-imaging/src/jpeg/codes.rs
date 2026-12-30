//! The shortest codes for what a picture writes: often used symbols in few
//! bits, rare ones in more (Huffman, 1952).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use sin_cast::SaturatingFrom;

use super::tokens::Tokens;

/// The longest a code may be, in bits.
const LONGEST: usize = 16;
/// Stands for no symbol, so that no code is all ones: that would look like
/// the end of the file.
const NONE: usize = 256;

/// The four codes of a file: of the means and of the other frequencies, for
/// brightness, then for colour.
pub(super) struct Codes {
    tables: Vec<Vec<u8>>,
    /// Each symbol's bits, above its length in the low byte, one code after
    /// another.
    words: Vec<u32>,
}

/// How often each symbol is written in each code, in all the bands.
fn counts(bands: &[Tokens]) -> [[u64; 256]; 4] {
    let mut counts = [[0; 256]; 4];
    for band in bands {
        let sums = counts.as_flattened_mut().iter_mut();
        sums.zip(band.counts.as_flattened()).for_each(|(sum, count)| *sum += u64::from(*count));
    }
    counts
}

impl Codes {
    /// The best for these bands.
    pub(super) fn of(bands: &[Tokens]) -> Self {
        let codes: Vec<Code> = counts(bands).iter().map(Code::of).collect();
        Self {
            words: codes.iter().flat_map(Code::words).collect(),
            tables: codes.into_iter().map(Code::table).collect(),
        }
    }

    /// The codes as the file has them.
    pub(super) fn tables(&self) -> &[Vec<u8>] {
        &self.tables
    }

    /// The bits of a piece's symbol, above its length in the low byte.
    #[inline]
    pub(super) fn word(&self, piece: u32) -> u32 {
        self.words.get(usize::saturating_from(piece & 0x3FF)).copied().unwrap_or_default()
    }
}

/// One code: how many symbols have each length, from one bit up, and the
/// symbols from the shortest to the longest.
pub(super) struct Code {
    lengths: [u8; LONGEST],
    symbols: Vec<u8>,
}

impl Code {
    pub(super) fn of(counts: &[u64; 256]) -> Self {
        let mut counts: Vec<u64> = counts.to_vec();
        // WHY: a decoder may refuse a code without a single symbol
        if let Some(first) = counts.first_mut() {
            *first += 1;
        }
        let mut depths = depths(&counts);
        while depths.iter().any(|depth| *depth > LONGEST) {
            counts.iter_mut().filter(|count| **count > 0).for_each(|count| *count = *count / 2 + 1);
            depths = self::depths(&counts);
        }
        let mut lengths = [0; LONGEST];
        let mut symbols = Vec::new();
        for (length, slot) in (1..).zip(&mut lengths) {
            let these = (0..=u8::MAX).zip(&depths).filter(|(_, depth)| **depth == length);
            let before = symbols.len();
            symbols.extend(these.map(|(symbol, _)| symbol));
            *slot = u8::saturating_from(symbols.len() - before);
        }
        Self { lengths, symbols }
    }

    /// As the file has it.
    fn table(self) -> Vec<u8> {
        [&self.lengths[..], &self.symbols].concat()
    }

    /// Each symbol's bits, above its length in the low byte: the shorter
    /// codes first, each one more than the last.
    pub(super) fn words(&self) -> [u32; 256] {
        let mut words = [0; 256];
        let lengths = (1_u32..).zip(self.lengths);
        let each = lengths.flat_map(|(length, count)| (0..count).map(move |_| length));
        let (mut next, mut before) = (0, 0);
        for (symbol, length) in self.symbols.iter().zip(each) {
            next <<= length - before;
            if let Some(word) = words.get_mut(usize::from(*symbol)) {
                *word = next << 8 | length;
            }
            next += 1;
            before = length;
        }
        words
    }
}

/// How many bits each symbol takes, nought if it is never used: the two
/// rarest are joined into one again and again, a bit longer each time.
fn depths(counts: &[u64]) -> Vec<usize> {
    let used = counts.iter().copied().enumerate().filter(|(_, count)| *count > 0);
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> =
        used.chain([(NONE, 0)]).map(|(symbol, count)| Reverse((count, symbol))).collect();
    let mut parents = vec![None; NONE + 1];
    while let Some(Reverse((rarest, one))) = heap.pop() {
        let Some(Reverse((rare, other))) = heap.pop() else { break };
        let joined = parents.len();
        parents.push(None);
        for child in [one, other] {
            parents.get_mut(child).into_iter().for_each(|parent| *parent = Some(joined));
        }
        heap.push(Reverse((rarest + rare, joined)));
    }
    let above = |node: usize| parents.get(node).copied().flatten();
    (0..NONE)
        .map(|symbol| std::iter::successors(above(symbol), |node| above(*node)).count())
        .collect()
}
