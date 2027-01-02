//! What is in a folder, with what an earlier scan kept of it.

use std::path::{Path, PathBuf};

use sin_core::Facts;

use crate::cache::Cache;
use crate::index::is_browsable;
use crate::listing::{Listing, list, these};

pub(crate) struct Listed {
    pub(crate) listing: Listing,
    pub(crate) cache: Cache,
    cache_file: Option<PathBuf>,
    /// The only files of the folder that were listed; none if all were.
    only: Vec<PathBuf>,
    /// Whether what is tucked away is left out.
    is_browsed: bool,
}

impl Listed {
    /// Only these files of the folder, or all of it if there are none.
    pub(crate) fn only(root: &Path, cache_file: Option<PathBuf>, files: &[PathBuf]) -> Self {
        let listing = if files.is_empty() { list(root) } else { these(root, files) };
        let cache = Cache::load(cache_file.as_deref());
        Self { listing, cache, cache_file, only: files.to_vec(), is_browsed: false }
    }

    pub(crate) fn open(root: &Path, cache_file: Option<PathBuf>) -> Self {
        Self::only(root, cache_file, &[])
    }

    /// Without what is tucked away.
    pub(crate) fn browsed(mut self) -> Self {
        self.listing.media.retain(is_browsable);
        self.is_browsed = true;
        self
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
        let read = if self.is_browsed { read.with_tucked(&self.cache) } else { read };
        let read = read.beside(&self.cache, &self.only)?;
        let saved = if read.is_kept_in(&self.cache) { Ok(()) } else { read.save(file) };
        saved.err().map(|error| format!("{}: {error}", file.display()))
    }
}
