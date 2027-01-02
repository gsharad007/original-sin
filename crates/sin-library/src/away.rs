//! Photos in an added folder that is not there now, such as one on a disk
//! not plugged in.
//!
//! They are shown as they were last read, with what was said of them, and
//! what is said of them now waits in the library until the folder is back.
//! Both are kept as notes: in the app's cache for each added folder that is
//! there, and beside the library's albums for those that wait.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use sin_catalog::{Entry, Held, Meta};
use sin_core::{Facts, Said};
use sin_engine::remembered;

mod housed;
mod keeping;
mod notes;
mod replaced;
mod strays;
mod waiting;

pub use housed::house;
pub(crate) use keeping::Keeping;
use notes::Notes;
pub(crate) use strays::Strays;
pub use waiting::{Failed, write};
pub(crate) use waiting::{settle, side_by_side};

/// One photo or virtual copy and what is said of it.
pub type Item = (PathBuf, u16, Held<Meta>);

/// An added folder, and whether it is there.
type Added = (PathBuf, bool);

/// Whether an added folder is there. One that holds nothing at all, but
/// did, is where a disk not plugged in would be.
#[must_use]
pub fn is_here(folder: &Path, scans: Option<&Path>) -> bool {
    let Ok(mut listing) = fs::read_dir(folder) else { return false };
    listing.next().is_some() || photos(folder, scans).is_empty()
}

/// The photos last read in an added folder.
pub(crate) fn photos(folder: &Path, scans: Option<&Path>) -> Vec<Facts> {
    scans.map(|scans| remembered(folder, scans)).unwrap_or_default()
}

/// The added folders that are not there, and what was said of the photos
/// in them.
#[derive(Debug, Default)]
pub(crate) struct Away {
    folders: Vec<PathBuf>,
    notes: Notes,
}

impl Away {
    /// What is known of the photos in the folders that are not there.
    pub(crate) fn open(root: &Path, added: &[Added], scans: Option<&Path>) -> Self {
        let away = added.iter().filter(|(_, here)| !here);
        let folders: Vec<PathBuf> = away.map(|(folder, _)| folder.clone()).collect();
        let mut notes = notes::of_folders(&folders, scans);
        if !folders.is_empty() {
            notes.extend(notes::read(&notes::waiting(root)));
        }
        Self { folders, notes }
    }

    /// Whether the photo is in a folder that is not there.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.folders.iter().any(|folder| path.starts_with(folder))
    }

    /// What was said of the photo, or what it said of itself.
    pub(crate) fn meta(&self, path: &Path, said: Option<&Said>) -> Meta {
        let kept = self.notes.get(&(path.to_path_buf(), 0)).cloned();
        kept.unwrap_or_else(|| said.map(Meta::told).unwrap_or_default())
    }

    /// The virtual copies of these photos in folders that are not there.
    pub(crate) fn copies(&self, photos: &[Entry]) -> Vec<Entry> {
        let away = photos.iter().filter(|photo| self.holds(photo.path()));
        let away: HashMap<&Path, &Entry> = away.map(|photo| (photo.path(), photo)).collect();
        let mut numbered: Vec<_> = self.notes.iter().filter(|((_, copy), _)| *copy > 0).collect();
        numbered.sort_by_key(|(photo, _)| *photo);
        let copy = |((path, copy), meta): (&(PathBuf, u16), &Meta)| {
            Some(away.get(path.as_path())?.copied(*copy, meta.clone()))
        };
        numbered.into_iter().filter_map(copy).collect()
    }
}

#[cfg(test)]
mod tests;
