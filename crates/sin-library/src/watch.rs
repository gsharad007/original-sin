//! Noticing photos added to or taken from a library's folders while it is
//! open, without a file system hook: each look reads the modification time
//! of every folder, and lists again only those that changed.
//!
//! A folder's time changes when a file in it is made, renamed or removed,
//! not when a file grows. So once photos change, the folders they changed
//! in are watched closely, file by file, until two looks in a row find the
//! same files at the same sizes: then a copy in progress has finished.
//! Sidecars and other files that are not photos or videos are ignored, so
//! the app's own writes do not count. Hidden folders are skipped, as the
//! library skips them.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sin_core::MediaKind;

/// A folder changed this close to being listed may change again within
/// the same tick of its clock, unseen: it is listed again next time. Some
/// disks keep times to two seconds.
const RACY: Duration = Duration::from_secs(3);

/// One file: its name, size and time.
type Stamp = (PathBuf, u64, Option<SystemTime>);

#[derive(Debug, Default)]
struct Seen {
    modified: Option<SystemTime>,
    listed: Option<SystemTime>,
    photos: BTreeSet<OsString>,
    folders: BTreeSet<PathBuf>,
}

impl Seen {
    /// Whether the folder must be listed again: its time moved, or it
    /// changed too shortly before it was listed to trust its time.
    fn stale(&self, modified: Option<SystemTime>) -> bool {
        let racy = match (self.modified, self.listed) {
            (Some(modified), Some(listed)) => {
                listed.duration_since(modified).map_or(true, |gap| gap < RACY)
            }
            _ => false,
        };
        modified != self.modified || racy
    }
}

/// What is known about every folder under the watched ones.
#[derive(Debug, Default)]
pub struct Watch {
    folders: BTreeMap<PathBuf, Seen>,
    /// Folders whose photos changed, watched until their files settle.
    changed: BTreeSet<PathBuf>,
    settling: Option<Vec<Stamp>>,
}

impl Watch {
    /// Starts watching these folders and every folder under them. A folder
    /// that is not there, such as a disk not plugged in, is watched for.
    #[must_use]
    pub fn new(roots: &[PathBuf]) -> Self {
        let mut watch = Self::default();
        for root in roots {
            watch.walk(root);
        }
        watch.changed.clear();
        watch
    }

    /// Looks again. True once photos were added or taken away and their
    /// files have stopped changing.
    pub fn look(&mut self) -> bool {
        let known: Vec<PathBuf> = self.folders.keys().cloned().collect();
        for folder in known {
            let modified = fs::metadata(&folder).and_then(|m| m.modified()).ok();
            if self.folders.get(&folder).is_some_and(|seen| seen.stale(modified)) {
                self.relist(&folder);
            }
        }
        self.settled()
    }

    fn settled(&mut self) -> bool {
        if self.changed.is_empty() {
            return false;
        }
        let now = stamps(&self.changed);
        if self.settling.as_ref() == Some(&now) {
            self.changed.clear();
            self.settling = None;
            true
        } else {
            self.settling = Some(now);
            false
        }
    }

    /// Takes in a folder and every folder under it.
    fn walk(&mut self, root: &Path) {
        let mut waiting = vec![root.to_path_buf()];
        while let Some(folder) = waiting.pop() {
            let seen = list(&folder);
            waiting.extend(seen.folders.iter().cloned());
            if !seen.photos.is_empty() {
                self.changed.insert(folder.clone());
            }
            self.folders.insert(folder, seen);
        }
    }

    /// Lists a folder again, noting whether its photos changed, and takes
    /// in the folders made in it and lets go of those taken away.
    fn relist(&mut self, folder: &Path) {
        let seen = list(folder);
        let old = self.folders.remove(folder).unwrap_or_default();
        if old.photos != seen.photos {
            self.changed.insert(folder.to_path_buf());
        }
        for gone in old.folders.difference(&seen.folders) {
            self.forget(gone);
        }
        for made in seen.folders.difference(&old.folders) {
            self.walk(made);
        }
        self.folders.insert(folder.to_path_buf(), seen);
    }

    /// Lets go of a folder taken away and every folder under it, noting a
    /// change if any held photos.
    fn forget(&mut self, gone: &Path) {
        let under: Vec<PathBuf> =
            self.folders.keys().filter(|folder| folder.starts_with(gone)).cloned().collect();
        self.changed.retain(|folder| !folder.starts_with(gone));
        let held = under.iter().filter_map(|folder| self.folders.remove(folder));
        if held.fold(false, |any, seen| any | !seen.photos.is_empty()) {
            self.changed.insert(gone.to_path_buf());
        }
    }
}

/// A folder's time, its photos and videos, and the folders in it that are
/// not hidden; nothing if it cannot be read.
fn list(folder: &Path) -> Seen {
    let modified = fs::metadata(folder).and_then(|m| m.modified()).ok();
    let mut seen = Seen { modified, listed: Some(sin_imaging::clock::now()), ..Seen::default() };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name();
        if kind.is_dir() && !hidden(&name) {
            seen.folders.insert(entry.path());
        } else if kind.is_file() && is_photo(&name) {
            seen.photos.insert(name);
        }
    }
    seen
}

fn hidden(name: &OsString) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || name == "@eaDir" || name.eq_ignore_ascii_case("$RECYCLE.BIN")
}

fn is_photo(name: &OsString) -> bool {
    let extension = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default();
    MediaKind::from_extension(extension).is_some()
}

/// Every photo in these folders, with its size and time.
fn stamps(folders: &BTreeSet<PathBuf>) -> Vec<Stamp> {
    let photos =
        folders.iter().flat_map(|folder| list(folder).photos.into_iter().map(|n| folder.join(n)));
    photos
        .map(|path| {
            let facts = fs::metadata(&path).ok();
            let size = facts.as_ref().map_or(0, fs::Metadata::len);
            let modified = facts.and_then(|facts| facts.modified().ok());
            (path, size, modified)
        })
        .collect()
}

#[cfg(test)]
mod tests;
