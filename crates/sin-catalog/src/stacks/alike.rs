//! Files of one folder that share a name or an identifier.

use std::ffi::OsStr;
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher, Hash, Hasher};

use rayon::slice::ParallelSliceMut as _;

use super::{Part, part};
use crate::Entry;
use crate::spread::picked;

/// A name in lower case, compared without writing it out.
pub(super) struct Lowered<'a>(pub(super) &'a OsStr);

impl Lowered<'_> {
    fn same(&self, other: &Self) -> bool {
        let (one, other) = (self.0.to_string_lossy(), other.0.to_string_lossy());
        one == other || lowered(&one).eq(lowered(&other))
    }
}

impl Hash for Lowered<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        lowered(&self.0.to_string_lossy()).for_each(|letter| letter.hash(state));
    }
}

impl PartialEq for Lowered<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.same(other)
    }
}

fn lowered(name: &str) -> impl Iterator<Item = char> {
    name.chars().flat_map(char::to_lowercase)
}

/// The files of each folder, but virtual copies and what a phone threw
/// away, that share a `key`, where more than one does and one of them is a
/// raw file or a video.
pub(super) fn groups<'a, K: Hash + PartialEq>(
    (entries, among): (&'a [Entry], &[usize]),
    key: impl Fn(&'a Entry) -> Option<K> + Sync + Send,
) -> Vec<Vec<usize>> {
    let of = |at: usize| entries.get(at).and_then(|entry| signature(entry, &key));
    let mut signed = picked(among, |_, &at| Some((of(at)?, at)));
    signed.par_sort_unstable();
    let kind = |at: usize| entries.get(at).and_then(part);
    let is_partner = |(_, at): &(u64, usize)| matches!(kind(*at), Some(Part::Raw | Part::Live));
    let alike = signed.chunk_by(|(one, _), (other, _)| one == other);
    let alike =
        alike.filter(|alike| is_several(alike)).filter(|alike| alike.iter().any(is_partner));
    let same = |at: usize| entries.get(at).map(|entry| (entry.folder(), key(entry)));
    alike.flat_map(|alike| shared(alike.iter().map(|(_, at)| *at).collect(), &same)).collect()
}

/// What tells the file's folder and key from others, but for two in very
/// many.
fn signature<'a, K: Hash>(entry: &'a Entry, key: impl Fn(&'a Entry) -> Option<K>) -> Option<u64> {
    let key = key(entry).filter(|_| !entry.is_copy() && !entry.is_trashed())?;
    let folder = entry.folder().as_os_str();
    Some(BuildHasherDefault::<DefaultHasher>::default().hash_one((folder, key)))
}

/// Those that share a key: as good as always all of them, for two keys
/// hardly ever have one hash.
fn shared<K: PartialEq>(alike: Vec<usize>, key: &impl Fn(usize) -> K) -> Vec<Vec<usize>> {
    let Some(first) = alike.first().map(|&at| key(at)) else { return Vec::new() };
    let (same, others): (Vec<_>, Vec<_>) = alike.into_iter().partition(|&at| key(at) == first);
    let same = Some(same).filter(|same| is_several(same));
    same.into_iter().chain(shared(others, key)).collect()
}

const fn is_several<T>(files: &[T]) -> bool {
    matches!(files, [_, _, ..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_told_apart_whatever_their_case() {
        let name = |name: &'static str| Lowered(OsStr::new(name));
        assert!(name("IMG_1") == name("img_1") && name("IMG_1") != name("IMG_2"));
        let hash = |of| BuildHasherDefault::<DefaultHasher>::default().hash_one(name(of));
        assert_eq!(hash("IMG_1"), hash("img_1"));
        assert_ne!(hash("IMG_1"), hash("IMG_2"));
    }

    #[test]
    fn those_that_share_a_key_come_together_and_one_alone_does_not() {
        assert_eq!(shared(vec![1, 2, 3, 4, 5], &|at| at % 3), [[1, 4], [2, 5]]);
    }
}
