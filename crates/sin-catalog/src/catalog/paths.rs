//! Where in the catalog the photo at each path is, and its virtual copies.

use std::borrow::Borrow;
use std::hash::{Hash, Hasher};
use std::path::Path;

use foldhash::{HashMap, HashMapExt as _};
use sin_core::Facts;

use crate::entry::Entry;
use crate::held::Held;

/// What was read from a photo, found by its path alone: the path itself is
/// not kept twice.
#[derive(Clone, Debug)]
struct AtPath(Held<Facts>);

impl Borrow<Path> for AtPath {
    fn borrow(&self) -> &Path {
        &self.0.path
    }
}

impl Hash for AtPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.path.hash(state);
    }
}

impl PartialEq for AtPath {
    fn eq(&self, other: &Self) -> bool {
        self.0.path == other.0.path
    }
}

impl Eq for AtPath {}

#[derive(Clone, Debug, Default)]
pub(super) struct Paths {
    photos: HashMap<AtPath, usize>,
    /// The virtual copies of each photo that has any.
    copies: HashMap<AtPath, Vec<usize>>,
}

impl Paths {
    /// Where each of these photos is.
    pub(super) fn of(entries: &[Entry]) -> Self {
        let photos = HashMap::with_capacity(entries.len());
        let mut paths = Self { photos, copies: HashMap::default() };
        for (at, entry) in entries.iter().enumerate() {
            paths.note(entry, at);
        }
        paths
    }

    /// Notes that this photo or virtual copy is at `at`.
    pub(super) fn note(&mut self, entry: &Entry, at: usize) {
        let path = AtPath(entry.facts.clone());
        if entry.is_copy() {
            self.copies.entry(path).or_default().push(at);
        } else {
            self.photos.insert(path, at);
        }
    }

    /// The photo at `path` itself.
    pub(super) fn photo(&self, path: &Path) -> Option<usize> {
        self.photos.get(path).copied()
    }

    /// The virtual copies of the photo at `path`.
    pub(super) fn copies(&self, path: &Path) -> &[usize] {
        self.copies.get(path).map_or(&[], Vec::as_slice)
    }

    /// Forgets the photo at `path` and its virtual copies, and says where
    /// they are.
    pub(super) fn leave(&mut self, path: &Path) -> Vec<usize> {
        let copies = self.copies.remove(path).unwrap_or_default();
        self.photos.remove(path).into_iter().chain(copies).collect()
    }

    /// Forgets those that `gone`, in order, says went, and moves the others
    /// to where they are without them.
    pub(super) fn close_up(&mut self, gone: &[usize]) {
        let moved = |at: usize| gone.binary_search(&at).err().map(|before| at - before);
        let stays = |at: &mut usize| moved(*at).map(|now| *at = now).is_some();
        self.photos.retain(|_, at| stays(at));
        self.copies.retain(|_, copies| {
            copies.retain_mut(stays);
            !copies.is_empty()
        });
    }
}
