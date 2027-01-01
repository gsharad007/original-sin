//! What is in a folder, with what an earlier scan kept of it.

use std::path::{Path, PathBuf};

use sin_core::Facts;

use crate::cache::{Cache, file_for};
use crate::listing::{Listing, list, these};

pub(crate) struct Listed {
    pub(crate) listing: Listing,
    pub(crate) cache: Cache,
    cache_file: Option<PathBuf>,
    /// The only files of the folder that were listed; none if all were.
    only: Vec<PathBuf>,
}

impl Listed {
    /// Only these files of the folder, or all of it if there are none.
    pub(crate) fn only(root: &Path, cache_folder: Option<&Path>, files: &[PathBuf]) -> Self {
        if files.is_empty() {
            return Self::open(root, cache_folder);
        }
        let cache_file = cache_folder.map(|folder| file_for(folder, root));
        let cache = Cache::load(cache_file.as_deref());
        Self { listing: these(root, files), cache, cache_file, only: files.to_vec() }
    }

    pub(crate) fn open(root: &Path, cache_folder: Option<&Path>) -> Self {
        let cache_file = cache_folder.map(|folder| file_for(folder, root));
        let cache = Cache::load(cache_file.as_deref());
        Self { listing: list(root), cache, cache_file, only: Vec::new() }
    }

    /// With each photo and video that holds nothing among those that could
    /// not be read.
    pub(crate) fn telling_empty(mut self, root: &Path) -> Self {
        let empty = self.listing.empty(root);
        self.listing.unreadable.extend(empty);
        self
    }

    /// Keeps what was read for next time, or says why it could not.
    pub(crate) fn remember(&self, facts: &[Facts]) -> Option<String> {
        let file = self.cache_file.as_ref()?;
        let read = Cache::remembering(&self.listing.media, facts);
        let read = read.beside(&self.cache, &self.only)?;
        let saved = if read.is_kept_in(&self.cache) { Ok(()) } else { read.save(file) };
        saved.err().map(|error| format!("{}: {error}", file.display()))
    }
}
