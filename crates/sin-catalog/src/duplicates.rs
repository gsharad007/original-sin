//! Finds groups of identical files and of photos that look alike.

use std::collections::HashMap;

use sin_core::{ContentHash, VisualHash};

/// Splits 64 bits into more chunks than the look-alike distance allows, so two
/// hashes that are close must agree on at least one whole chunk.
const CHUNKS: u32 = VisualHash::LOOKALIKE_MAX_DISTANCE + 1;

struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn new(size: usize) -> Self {
        Self { parent: (0..size).collect() }
    }

    fn root(&mut self, mut at: usize) -> usize {
        while self.parent[at] != at {
            self.parent[at] = self.parent[self.parent[at]];
            at = self.parent[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }

    fn into_sets(mut self, ids: &[usize]) -> Vec<Vec<usize>> {
        let mut sets: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, id) in ids.iter().enumerate() {
            let root = self.root(at);
            sets.entry(root).or_default().push(*id);
        }
        let mut sets: Vec<Vec<usize>> = sets.into_values().filter(|s| s.len() > 1).collect();
        for set in &mut sets {
            set.sort_unstable();
        }
        sets.sort_unstable();
        sets
    }
}

const fn chunk(bits: u64, index: u32) -> u64 {
    let width = 64 / CHUNKS + 1;
    (bits >> (index * width)) & ((1 << width) - 1)
}

/// Groups ids whose content hashes are equal.
pub(crate) fn identical(items: &[(usize, ContentHash)]) -> Vec<Vec<usize>> {
    let mut groups = Groups::new(items.len());
    let mut first: HashMap<ContentHash, usize> = HashMap::new();
    for (at, (_, hash)) in items.iter().enumerate() {
        if let Some(&seen) = first.get(hash) {
            groups.join(seen, at);
        } else {
            first.insert(*hash, at);
        }
    }
    groups.into_sets(&items.iter().map(|(id, _)| *id).collect::<Vec<_>>())
}

/// Groups ids whose visual hashes are within the look-alike distance.
pub(crate) fn alike(items: &[(usize, VisualHash)]) -> Vec<Vec<usize>> {
    let mut groups = Groups::new(items.len());
    let mut buckets: HashMap<(u32, u64), Vec<usize>> = HashMap::new();
    for (at, (_, hash)) in items.iter().enumerate() {
        for index in 0..CHUNKS {
            buckets.entry((index, chunk(hash.bits(), index))).or_default().push(at);
        }
    }
    for members in buckets.values() {
        for (i, &a) in members.iter().enumerate() {
            for &b in &members[i + 1..] {
                if items[a].1.looks_like(items[b].1) {
                    groups.join(a, b);
                }
            }
        }
    }
    groups.into_sets(&items.iter().map(|(id, _)| *id).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn identical_hashes_form_groups() {
        let a = ContentHash::from_bytes([1; 32]);
        let b = ContentHash::from_bytes([2; 32]);
        let groups = identical(&[(10, a), (11, b), (12, a), (13, a)]);
        assert_eq!(groups, [vec![10, 12, 13]]);
    }

    #[test]
    fn near_visual_hashes_group_and_far_ones_do_not() {
        let base = 0x0123_4567_89AB_CDEF_u64;
        let items = [
            (1, VisualHash::from_bits(base)),
            (2, VisualHash::from_bits(base ^ 0b11_1111)),
            (3, VisualHash::from_bits(!base)),
            (4, VisualHash::from_bits(base ^ 0b111_1111)),
        ];
        assert_eq!(alike(&items), [vec![1, 2, 4]]);
    }

    proptest! {
        #[test]
        fn bucketing_finds_every_close_pair(a in any::<u64>(), flips in proptest::collection::btree_set(0u32..64, 0..=6)) {
            let b = flips.iter().fold(a, |bits, flip| bits ^ (1 << flip));
            let groups = alike(&[(0, VisualHash::from_bits(a)), (1, VisualHash::from_bits(b))]);
            prop_assert_eq!(groups, vec![vec![0, 1]]);
        }
    }
}
