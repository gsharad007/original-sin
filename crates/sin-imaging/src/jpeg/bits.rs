//! Codes put one after another into bytes.

use sin_cast::SaturatingFrom;

use super::codes::Codes;
use super::tokens::Tokens;

/// A band in these codes, filled up to a whole byte.
pub(super) fn written(band: &Tokens, codes: &Codes) -> Vec<u8> {
    let mut bits = Bits { bytes: Vec::with_capacity(band.pieces.len() * 2), held: 0, count: 0 };
    for piece in &band.pieces {
        let word = codes.word(*piece);
        let follow = piece & 0xF;
        let all = u64::from(word >> 8) << follow | u64::from(piece >> 16);
        bits.put(all, (word & 0xFF) + follow);
    }
    bits.filled()
}

struct Bits {
    bytes: Vec<u8>,
    /// Bits not written yet, the last in the lowest place, below any that
    /// are.
    held: u64,
    count: u32,
}

impl Bits {
    /// Adds the lowest `count` bits of `bits`, of which there are fewer than
    /// 32.
    #[inline]
    fn put(&mut self, bits: u64, count: u32) {
        self.held = self.held << count | bits;
        self.count += count;
        if self.count >= 32 {
            self.count -= 32;
            let word = u32::saturating_from(self.held >> self.count & 0xFFFF_FFFF);
            self.push(word);
        }
    }

    /// Writes four bytes. A byte of all ones would begin a marker, and is
    /// followed by an empty one to say that it does not.
    #[inline]
    fn push(&mut self, word: u32) {
        let has_ones = (!word).wrapping_sub(0x0101_0101) & word & 0x8080_8080 != 0;
        if has_ones {
            word.to_be_bytes().into_iter().for_each(|byte| self.stuffed(byte));
        } else {
            self.bytes.extend_from_slice(&word.to_be_bytes());
        }
    }

    fn stuffed(&mut self, byte: u8) {
        self.bytes.push(byte);
        if byte == 0xFF {
            self.bytes.push(0);
        }
    }

    /// The bytes, the last filled up with ones.
    fn filled(mut self) -> Vec<u8> {
        let missing = self.count.next_multiple_of(8) - self.count;
        self.put((1 << missing) - 1, missing);
        let [.., a, b, c, d] = (self.held << (32 - self.count) & 0xFFFF_FFFF).to_be_bytes();
        let left = usize::saturating_from(self.count / 8);
        [a, b, c, d].into_iter().take(left).for_each(|byte| self.stuffed(byte));
        self.bytes
    }
}
