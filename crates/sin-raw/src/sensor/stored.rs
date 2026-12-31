//! Samples stored as they are: a byte, two bytes in the file's order, or
//! packed most significant bit first, each row starting on a byte.

use rayon::prelude::*;
use sin_cast::SaturatingFrom;

use super::super::bits::Reader;
use super::super::tiff::Order;
use super::Shape;

/// One tile or strip: where it sits in the picture, its size in pixels
/// and its bytes.
pub(super) struct Piece<'f> {
    pub left: usize,
    pub top: usize,
    pub wide: usize,
    pub long: usize,
    pub bytes: &'f [u8],
}

impl Piece<'_> {
    /// Unpacks what it has of row `y` into its place on that row.
    fn unpack(&self, (y, out): (usize, &mut [u16]), (order, shape): (Order, &Shape)) {
        let bytes = (self.wide * shape.samples * usize::saturating_from(shape.bits)).div_ceil(8);
        let down = y.checked_sub(self.top).filter(|&down| down < self.long);
        let row = down.and_then(|down| self.bytes.get(down * bytes..(down + 1) * bytes));
        let place = out.get_mut(self.left * shape.samples..).unwrap_or_default().iter_mut();
        let slots = place.take(self.wide * shape.samples);
        row.into_iter().zip([slots]).for_each(|(row, slots)| read(slots, row, (shape.bits, order)));
    }
}

/// Reads the samples of a row, each of so many bits.
fn read<'a>(slots: impl Iterator<Item = &'a mut u16>, row: &[u8], kind: (u32, Order)) {
    match kind {
        (8, _) => slots.zip(row).for_each(|(slot, &byte)| *slot = u16::from(byte)),
        (16, Order::Little) => pairs(slots, row, u16::from_le_bytes),
        (16, Order::Big) => pairs(slots, row, u16::from_be_bytes),
        (bits, _) => {
            let mut packed = Reader::new(row);
            slots.for_each(|slot| *slot = u16::saturating_from(packed.bits(bits)));
        }
    }
}

fn pairs<'a>(slots: impl Iterator<Item = &'a mut u16>, row: &[u8], read: fn([u8; 2]) -> u16) {
    slots.zip(row.as_chunks().0).for_each(|(slot, &pair)| *slot = read(pair));
}

/// The samples of all the pieces, put together a row at a time.
pub(super) fn uncompressed(order: Order, pieces: &[Piece<'_>], shape: &Shape) -> Vec<u16> {
    let mut out = vec![0; shape.row() * shape.height];
    out.par_chunks_mut(shape.row()).enumerate().for_each(|(y, row)| {
        for piece in pieces {
            piece.unpack((y, row), (order, shape));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_keep_to_their_own_place() {
        let bytes: Vec<u8> = (1..=36).collect();
        let shape = Shape { width: 4, height: 3, samples: 3, bits: 8 };
        // WHY: the second has a row more than it is long, and the third's place is left be
        let piece = |left, top, long, bytes| Piece { left, top, wide: 2, long, bytes };
        let pieces =
            [piece(0, 0, 3, &bytes[..18]), piece(2, 0, 2, &bytes[18..]), piece(2, 2, 1, &[])];
        let found = uncompressed(Order::Little, &pieces, &shape);
        let expected = [
            [1, 2, 3, 4, 5, 6, 19, 20, 21, 22, 23, 24],
            [7, 8, 9, 10, 11, 12, 25, 26, 27, 28, 29, 30],
            [13, 14, 15, 16, 17, 18, 0, 0, 0, 0, 0, 0],
        ];
        assert_eq!(found, expected.concat());
    }
}
