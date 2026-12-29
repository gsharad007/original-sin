//! Finds which of many pictures look like one, without comparing it with
//! each of them.

use sin_cast::SaturatingFrom;

use crate::hash::VisualHash;

/// How many pieces a hash is cut into.
///
/// Two pictures that differ in few bits differ in fewer yet in some piece:
/// at most a quarter of them.
const PIECES: u32 = 4;
/// How many bits each piece has.
const WIDTH: u32 = u64::BITS / PIECES;
/// The bits of one piece.
const PIECE: u64 = (1 << WIDTH) - 1;

/// Many pictures' hashes, each with what it is the hash of, shelved by
/// their pieces.
#[derive(Clone, Debug)]
pub struct Alike<T> {
    /// The most bits the hashes of two pictures that look alike differ in.
    distance: u32,
    /// Every way a piece may differ when it is the piece that differs least.
    near: Vec<u64>,
    /// How many pictures come before those of each shelf.
    before: Vec<usize>,
    /// The pictures, shelf after shelf.
    shelved: Vec<(VisualHash, T)>,
}

impl<T: Copy> Alike<T> {
    /// Files these pictures.
    pub fn new(pictures: impl IntoIterator<Item = (VisualHash, T)>) -> Self {
        Self::within(VisualHash::LOOKALIKE_MAX_DISTANCE, pictures)
    }

    /// Files these pictures, taking those whose hashes differ in at most
    /// `distance` bits for alike.
    pub fn within(distance: u32, pictures: impl IntoIterator<Item = (VisualHash, T)>) -> Self {
        let each = |picture: (VisualHash, T)| pieces(picture.0).map(move |at| (shelf(at), picture));
        let mut shelved: Vec<(usize, (VisualHash, T))> =
            pictures.into_iter().flat_map(each).collect();
        shelved.sort_by_key(|&(shelf, _)| shelf);
        let near = (0..=PIECE).filter(|ways| ways.count_ones() <= distance / PIECES).collect();
        let before = before_each(shelved.iter().map(|&(shelf, _)| shelf));
        Self { distance, near, before, shelved: shelved.into_iter().map(|(_, one)| one).collect() }
    }

    fn on_shelf(&self, at: usize) -> Option<&[(VisualHash, T)]> {
        self.shelved.get(*self.before.get(at)?..*self.before.get(at + 1)?)
    }

    /// Each picture filed that looks like the one with this hash, once.
    pub fn like(&self, hash: VisualHash) -> impl Iterator<Item = T> {
        let near =
            pieces(hash).flat_map(|(at, bits)| self.near.iter().map(move |n| (at, bits ^ n)));
        let filed = near.filter_map(|piece| Some((piece.0, self.on_shelf(shelf(piece))?)));
        filed.flat_map(move |(at, sharing)| {
            let alike = sharing.iter().filter(move |(o, _)| hash.distance(*o) <= self.distance);
            alike.filter(move |(o, _)| self.first_near(hash, *o) == Some(at)).map(|&(_, of)| of)
        })
    }

    /// The first piece the two hashes are near in: pictures near in more are
    /// met once in each.
    fn first_near(&self, hash: VisualHash, other: VisualHash) -> Option<u32> {
        let mut both = pieces(hash).zip(pieces(other));
        let near = |a: u64, b: u64| (a ^ b).count_ones() <= self.distance / PIECES;
        both.find(|((_, a), (_, b))| near(*a, *b)).map(|((at, _), _)| at)
    }
}

/// A piece of a hash: which one it is, and its bits.
type Piece = (u32, u64);

fn pieces(hash: VisualHash) -> impl Iterator<Item = Piece> {
    (0..PIECES).map(move |at| (at, (hash.bits() >> (at * WIDTH)) & PIECE))
}

fn shelf((at, bits): Piece) -> usize {
    usize::saturating_from((u64::from(at) << WIDTH) | bits)
}

/// How many of these shelves, in order, come before each shelf there is, and
/// last how many there are.
fn before_each(shelves: impl Iterator<Item = usize>) -> Vec<usize> {
    let (mut before, mut count) = (Vec::new(), 0);
    for shelf in shelves {
        before.resize(before.len().max(shelf + 1), count);
        count += 1;
    }
    before.resize(shelf((PIECES, 0)) + 1, count);
    before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_near_in_every_piece_is_met_once() {
        let pictures = [0, 0x0001_0001_0001_0001, u64::MAX].map(VisualHash::from_bits);
        let alike = Alike::within(4, pictures.into_iter().zip(0..));
        let mut found: Vec<u32> = alike.like(VisualHash::from_bits(0)).collect();
        found.sort_unstable();
        assert_eq!(found, [0, 1]);
    }
}
