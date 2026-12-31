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
        let all = (u64::from(word >> 8) << follow) + u64::from(piece >> 16);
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
        self.held = (self.held << count) + bits;
        self.count += count;
        if self.count >= 32 {
            self.count -= 32;
            let word = u32::saturating_from(self.held >> self.count & 0xFFFF_FFFF);
            self.push(word);
        }
    }

    /// Writes four bytes.
    #[inline]
    fn push(&mut self, word: u32) {
        if has_ones(word) {
            word.to_be_bytes().into_iter().for_each(|byte| self.stuffed(byte));
        } else {
            self.bytes.extend_from_slice(&word.to_be_bytes());
        }
    }

    /// Writes a byte. One of all ones would begin a marker, and is followed
    /// by an empty one to say that it does not.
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

/// Whether one of the four bytes is all ones.
#[inline]
const fn has_ones(word: u32) -> bool {
    (!word).wrapping_sub(0x0101_0101) & word & 0x8080_8080 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_together(pieces: &[(u64, u32)]) -> Vec<u8> {
        let mut bits = Bits { bytes: Vec::new(), held: 0, count: 0 };
        for (piece, count) in pieces {
            bits.put(*piece, *count);
        }
        bits.filled()
    }

    #[test]
    fn bits_are_put_side_by_side_and_the_last_byte_is_filled_with_ones() {
        assert_eq!(put_together(&[]), [0_u8; 0]);
        assert_eq!(put_together(&[(0b101, 3)]), [0b1011_1111]);
        assert_eq!(put_together(&[(0b101, 3), (0, 5)]), [0b1010_0000]);
        assert_eq!(put_together(&[(0b1, 1), (0x1234, 16), (0b01, 2)]), [0x89, 0x1A, 0b0011_1111]);
        assert_eq!(put_together(&[(0x12_3456, 24), (0x78_9ABC, 24)]), [18, 52, 86, 120, 154, 188]);
    }

    #[test]
    fn a_byte_of_ones_is_followed_by_an_empty_one() {
        assert_eq!(put_together(&[(0x1F, 5)]), [0xFF, 0]);
        assert_eq!(put_together(&[(0x01FF, 16), (0xFF02, 16)]), [1, 0xFF, 0, 0xFF, 0, 2]);
        for word in [0xFF00_0000, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0x01FF_FE80, u32::MAX] {
            assert!(has_ones(word), "{word:x}");
        }
        for word in [0, 1, 0x0101_0101, 0x7F7F_7F7F, 0x8080_8080, 0xFEFE_FEFE, 0x0FF0_0FF0] {
            assert!(!has_ones(word), "{word:x}");
        }
    }
}
