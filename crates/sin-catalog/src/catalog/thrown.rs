//! Photos a phone threw away whose files are still in the library.

use std::path::PathBuf;

use foldhash::HashSet;
use sin_core::ContentHash;

use super::Catalog;
use crate::entry::Entry;
use crate::spread::picked;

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
        let files = photos.iter().filter_map(|&at| Some((at, self.get(at)?)));
        let files = files.filter(|(_, entry)| !entry.is_copy());
        let files: Vec<_> = files.map(|(at, entry)| (at, entry.facts.content)).collect();
        let kept = self.in_use(&files.iter().map(|(_, content)| *content).collect());
        files.into_iter().filter(|(_, content)| !kept.contains(content)).map(|(at, _)| at).collect()
    }

    /// Which of these contents a photo in use has.
    fn in_use(&self, asked: &HashSet<ContentHash>) -> HashSet<ContentHash> {
        let is_kept = |entry: &Entry| !entry.is_copy() && !entry.is_trashed();
        let asked_for = |content: &ContentHash| asked.contains(content);
        let entries = if asked.is_empty() { &[][..] } else { self.entries() };
        let kept =
            |entry: &Entry| Some(entry.facts.content).filter(asked_for).filter(|_| is_kept(entry));
        picked(entries, |_, entry| kept(entry)).into_iter().collect()
    }
}
