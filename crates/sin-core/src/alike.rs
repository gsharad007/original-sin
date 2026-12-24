//! Finds which of many pictures look like one, without comparing it with
//! each of them.

use std::collections::HashMap;

use crate::hash::VisualHash;

/// How many pieces a hash is cut into: one more than the bits two pictures
/// that look alike may differ in, so they agree on at least one whole piece.
const PIECES: u32 = VisualHash::LOOKALIKE_MAX_DISTANCE + 1;
/// How many bits each piece has.
const WIDTH: u32 = u64::BITS / PIECES;

/// A piece of a hash: which one it is, and its bits.
type Piece = (u32, u64);

/// Many pictures' hashes, each with what it is the hash of, filed by their
/// pieces.
#[derive(Clone, Debug)]
pub struct Alike<T> {
    filed: HashMap<Piece, Vec<(VisualHash, T)>>,
}

impl<T: Copy> Alike<T> {
    /// Files these pictures.
    pub fn new(pictures: impl IntoIterator<Item = (VisualHash, T)>) -> Self {
        let mut filed: HashMap<Piece, Vec<(VisualHash, T)>> = HashMap::new();
        for (hash, of) in pictures {
            pieces(hash).for_each(|piece| filed.entry(piece).or_default().push((hash, of)));
        }
        Self { filed }
    }

    /// Each picture filed that looks like the one with this hash, once.
    pub fn like(&self, hash: VisualHash) -> impl Iterator<Item = T> {
        let filed = pieces(hash).filter_map(|piece| Some((piece, self.filed.get(&piece)?)));
        filed.flat_map(move |(piece, sharing)| {
            let alike = sharing.iter().filter(move |(other, _)| hash.looks_like(*other));
            alike.filter(move |(other, _)| first_shared(hash, *other, piece)).map(|&(_, of)| of)
        })
    }
}

/// Whether this is the first piece the two hashes share: pictures sharing
/// more are met once in each.
fn first_shared(hash: VisualHash, other: VisualHash, piece: Piece) -> bool {
    pieces(hash).zip(pieces(other)).find(|(a, b)| a == b).is_some_and(|(a, _)| a == piece)
}

fn pieces(hash: VisualHash) -> impl Iterator<Item = Piece> {
    (0..PIECES).map(move |at| (at, (hash.bits() >> (at * WIDTH)) & ((1 << WIDTH) - 1)))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn finds_each_look_alike_once_and_nothing_else(
            hash in any::<u64>(),
            flips in prop::collection::vec(prop::collection::btree_set(0u32..64, 0..=9), 0..20),
        ) {
            let hash = VisualHash::from_bits(hash);
            let flipped = |flips: &std::collections::BTreeSet<u32>| {
                VisualHash::from_bits(flips.iter().fold(hash.bits(), |bits, flip| bits ^ (1 << flip)))
            };
            let pictures: Vec<_> = flips.iter().map(flipped).zip(0usize..).collect();
            let mut found: Vec<_> = Alike::new(pictures.clone()).like(hash).collect();
            found.sort_unstable();
            let each = pictures.iter().filter(|(other, _)| hash.looks_like(*other));
            prop_assert_eq!(found, each.map(|&(_, at)| at).collect::<Vec<_>>());
        }
    }
}
