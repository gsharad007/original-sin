//! Finds groups of identical files and of photos that look alike, and the
//! photos worth comparing for near-duplicates: a scene shot again.

use std::hash::Hash;

use foldhash::{HashMap, HashMapExt as _};
use rayon::prelude::*;
use sin_core::{Alike, VisualHash};

/// How long after a photo, at most, one taken of the same scene again is
/// looked for.
pub(crate) const RESHOT: i64 = 15 * 60;
/// The most photos taken after each one it is compared with, so a run of
/// thousands stamped with one second stays quick.
const NEXT: usize = 50;
/// The fewest photos worth comparing with those after them on another core.
const FEWEST: usize = 256;

struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn new(size: usize) -> Self {
        Self { parent: (0..size).collect() }
    }

    fn root(&mut self, mut at: usize) -> usize {
        while let Some(&up) = self.parent.get(at).filter(|&&up| up != at) {
            let grand = self.parent.get(up).copied().unwrap_or(up);
            self.parent.get_mut(at).into_iter().for_each(|slot| *slot = grand);
            at = grand;
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent.get_mut(a.max(b)).into_iter().for_each(|slot| *slot = a.min(b));
    }

    fn join_all(&mut self, pairs: impl IntoIterator<Item = (usize, usize)>) {
        for (a, b) in pairs {
            self.join(a, b);
        }
    }

    /// The sets of more than one, each member by its id among `ids`.
    fn into_sets(mut self, ids: &[usize]) -> Vec<Vec<usize>> {
        let mut sets: HashMap<usize, Vec<usize>> = HashMap::new();
        // WHY: the first of a set is its root, so a photo alone in one never gets here
        let rooted = (0..ids.len()).map(|at| (at, self.root(at)));
        for (at, root) in rooted.filter(|(at, root)| at != root) {
            sets.entry(root).or_insert_with(|| vec![root]).push(at);
        }
        let mut sets: Vec<Vec<usize>> = sets.into_values().map(|set| named(&set, ids)).collect();
        sets.sort_unstable();
        sets
    }
}

/// The ids at these places, in order.
fn named(places: &[usize], ids: &[usize]) -> Vec<usize> {
    let mut named: Vec<usize> = places.iter().filter_map(|&at| ids.get(at).copied()).collect();
    named.sort_unstable();
    named
}

/// Joins the places of equal items, and gives the first place of each.
fn join_equal<T: Copy + Eq + Hash>(
    groups: &mut Groups,
    items: impl Iterator<Item = T>,
) -> HashMap<T, usize> {
    let mut first = HashMap::new();
    for (at, item) in items.enumerate() {
        groups.join(*first.entry(item).or_insert(at), at);
    }
    first
}

/// Groups ids whose items, such as content hashes, are equal.
pub(crate) fn identical<T: Copy + Eq + Hash>(items: &[(usize, T)]) -> Vec<Vec<usize>> {
    let mut groups = Groups::new(items.len());
    join_equal(&mut groups, items.iter().map(|&(_, item)| item));
    groups.into_sets(&items.iter().map(|(id, _)| *id).collect::<Vec<_>>())
}

/// Each pair of `(seconds, id)` taken no more than [`RESHOT`] apart that is
/// `alike`, each with at most the next [`NEXT`] after it.
pub(crate) fn nearby(
    mut times: Vec<(i64, usize)>,
    alike: impl Fn(usize, usize) -> bool + Sync,
) -> Vec<(usize, usize)> {
    times.par_sort_unstable();
    let alike = &alike;
    let each = times.par_iter().enumerate().with_min_len(FEWEST);
    let pairs = each.flat_map_iter(|(at, &(taken, id))| {
        let after = times.get(at + 1..).unwrap_or_default().iter().take(NEXT);
        let soon = after.take_while(move |(then, _)| then - taken <= RESHOT);
        soon.map(move |&(_, other)| (id, other)).filter(move |&(id, other)| alike(id, other))
    });
    pairs.collect()
}

/// Groups of positions among `size`, joined pair by pair.
pub(crate) fn paired(
    size: usize,
    pairs: impl IntoIterator<Item = (usize, usize)>,
) -> Vec<Vec<usize>> {
    let mut groups = Groups::new(size);
    groups.join_all(pairs);
    groups.into_sets(&(0..size).collect::<Vec<_>>())
}

/// Each member of each set with the next, which links the whole set.
pub(crate) fn linked(sets: &[Vec<usize>]) -> impl Iterator<Item = (usize, usize)> {
    sets.iter().flat_map(|set| set.iter().copied().zip(set.iter().copied().skip(1)))
}

/// Groups ids whose visual hashes differ in at most `distance` bits.
pub(crate) fn alike(distance: u32, items: &[(usize, VisualHash)]) -> Vec<Vec<usize>> {
    let mut groups = Groups::new(items.len());
    let looks = join_equal(&mut groups, items.iter().map(|&(_, look)| look));
    let filed = Alike::within(distance, looks.iter().map(|(&look, &at)| (look, at)));
    let looks: Vec<(VisualHash, usize)> = looks.into_iter().collect();
    let like = |&(look, at): &(VisualHash, usize)| filed.like(look).map(move |other| (at, other));
    let pairs: Vec<(usize, usize)> = looks.par_iter().flat_map_iter(like).collect();
    groups.join_all(pairs);
    groups.into_sets(&items.iter().map(|(id, _)| *id).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use sin_core::ContentHash;

    use super::*;

    #[test]
    fn only_photos_taken_soon_after_each_other_are_compared() {
        let times = vec![(1000, 7), (0, 3), (10, 4), (RESHOT, 5), (RESHOT + 11, 6)];
        assert_eq!(nearby(times, |_, _| true), [(3, 4), (3, 5), (4, 5), (5, 6), (5, 7), (6, 7)]);
        let crowd: Vec<(i64, usize)> = (0..200).map(|id| (0, id)).collect();
        assert_eq!(
            nearby(crowd, |_, _| true).len(),
            (0..200).map(|at: usize| (199 - at).min(NEXT)).sum::<usize>()
        );
        assert_eq!(paired(5, [(0, 3), (3, 4)]), [vec![0, 3, 4]]);
    }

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
        assert_eq!(alike(6, &items), [vec![1, 2, 4]]);
        assert_eq!(alike(5, &items), [vec![2, 4]]);
    }

    proptest! {
        #[test]
        fn bucketing_finds_every_close_pair(a in any::<u64>(), flips in proptest::collection::btree_set(0u32..64, 0..=6)) {
            let b = flips.iter().fold(a, |bits, flip| bits ^ (1 << flip));
            let groups = alike(6, &[(0, VisualHash::from_bits(a)), (1, VisualHash::from_bits(b))]);
            prop_assert_eq!(groups, vec![vec![0, 1]]);
        }
    }
}
