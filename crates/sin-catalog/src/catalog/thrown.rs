//! Photos a phone threw away whose files are still in the library.

use std::collections::HashSet;
use std::path::PathBuf;

use super::Catalog;
use crate::entry::Entry;

impl Catalog {
    /// Each photo a phone threw away, but whose file is still here, with
    /// where it goes when put back: its earlier name, beside it.
    #[must_use]
    pub fn put_back(&self, photos: &[usize]) -> Vec<(PathBuf, PathBuf)> {
        let files = photos.iter().filter_map(|&at| self.get(at)).filter(|entry| !entry.is_copy());
        let back = |entry: &Entry| {
            let name = entry.facts.name_before_trash()?;
            Some((entry.path().to_path_buf(), entry.path().with_file_name(name)))
        };
        files.filter_map(back).collect()
    }

    /// A photo in use that is the one a phone threw away at `at`, byte for
    /// byte, if there is one.
    #[must_use]
    pub fn still_kept(&self, at: usize) -> Option<&Entry> {
        let content = self.get(at)?.facts.content;
        let is_it = |entry: &&Entry| entry.facts.content == content && !entry.is_trashed();
        self.files().find(is_it)
    }

    /// Which of these photos no photo in use is, byte for byte.
    #[must_use]
    pub fn kept_nowhere_else(&self, photos: &[usize]) -> Vec<usize> {
        let in_use = self.files().filter(|entry| !entry.is_trashed());
        let kept: HashSet<_> = in_use.map(|entry| entry.facts.content).collect();
        let is_lost = |at: &&usize| {
            self.get(**at).is_some_and(|e| !e.is_copy() && !kept.contains(&e.facts.content))
        };
        photos.iter().filter(is_lost).copied().collect()
    }
}
