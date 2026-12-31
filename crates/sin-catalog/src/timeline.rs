//! When photos were taken, in order: runs, events and trips are found along
//! it, without looking at every photo again for each.

use rayon::slice::ParallelSliceMut as _;

use crate::entry::Entry;
use crate::spread::picked;

/// When a photo was taken, in seconds by its own clock, and its place among
/// the photos.
pub(crate) type Taken = (i64, usize);

/// Each photo that says when it was taken, and that no phone threw away.
pub(crate) fn of(entries: &[Entry]) -> Vec<Taken> {
    let mut taken = picked(entries, |at, entry| {
        let taken = entry.taken()?;
        (!entry.is_trashed()).then_some((taken, at))
    });
    taken.par_sort_unstable();
    taken
}
