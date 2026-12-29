//! Noting what is said of the photos in an added folder that is there, for
//! when it is not.

use std::io;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Entry, Meta};
use sin_imaging::files::replace_cached;

use super::notes;

/// The notes of an added folder, to be written anew once its photos are
/// read.
pub(crate) struct Keeping {
    folder: PathBuf,
    file: PathBuf,
    /// How long the notes were before the photos were read: what is said
    /// meanwhile comes after.
    length: usize,
}

impl Keeping {
    pub(crate) fn start(folder: &Path, scans: &Path) -> Self {
        let file = notes::of_folder(folder, scans);
        let length = notes::text_of(&file).len();
        Self { folder: folder.to_path_buf(), file, length }
    }

    /// Notes what is said of each photo in the folder, unless it is what
    /// the photo says of itself.
    pub(crate) fn finish(self, entries: &[Entry]) -> io::Result<()> {
        let within = entries.par_iter().filter(|entry| entry.path().starts_with(&self.folder));
        let said = within.filter(|entry| entry.is_copy() || entry.meta != told(entry));
        let text: String = said.map(|e| notes::line(e.path(), e.copy, &e.meta)).collect();
        let _writing = notes::writing(&self.file);
        let before = notes::text_of(&self.file);
        let text = text + before.get(self.length..).unwrap_or_default();
        if text == before { Ok(()) } else { replace_cached(&self.file, text.as_bytes()) }
    }
}

fn told(entry: &Entry) -> Meta {
    entry.facts.said.as_deref().map(Meta::told).unwrap_or_default()
}
