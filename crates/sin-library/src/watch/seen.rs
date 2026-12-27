//! A folder as it was when it was last listed.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sin_core::MediaKind;

use crate::retold::is_sidecar;
use crate::sidecar::{ALBUMS, FOLDER, SHARES};

/// A folder changed this close to being listed may change again within
/// the same tick of its clock, unseen: it is listed again next time. Some
/// disks keep times to two seconds.
pub(super) const RACY: Duration = Duration::from_secs(3);

/// How big a file is and when it last changed.
pub(super) type Mark = (u64, Option<SystemTime>);
pub(super) type Files = BTreeMap<OsString, Mark>;

#[derive(Debug, Default)]
pub(super) struct Seen {
    pub(super) modified: Option<SystemTime>,
    pub(super) listed: Option<SystemTime>,
    pub(super) photos: Files,
    pub(super) sidecars: Files,
    pub(super) folders: BTreeSet<PathBuf>,
}

impl Seen {
    /// Whether the folder must be listed again: its time moved, or it
    /// changed too shortly before it was listed to trust its time.
    pub(super) fn stale(&self, modified: Option<SystemTime>) -> bool {
        let racy = match (self.modified, self.listed) {
            (Some(modified), Some(listed)) => {
                listed.duration_since(modified).map_or(true, |gap| gap < RACY)
            }
            _ => false,
        };
        modified != self.modified || racy
    }

    pub(super) fn files(&self) -> usize {
        self.photos.len() + self.sidecars.len()
    }

    fn take(&mut self, entry: &fs::DirEntry) {
        let Ok(kind) = entry.file_type() else { return };
        let name = entry.file_name();
        self.folders.extend((kind.is_dir() && !hidden(&name)).then(|| entry.path()));
        let files = if is_photo(&name) { &mut self.photos } else { &mut self.sidecars };
        if kind.is_file() && (is_photo(&name) || is_said(&name)) {
            let facts = entry.metadata().ok();
            files.insert(name, facts.map(|facts| mark(&facts)).unwrap_or_default());
        }
    }
}

/// The files that are in only one of these, or not the same in both, as the
/// second has them.
pub(super) fn differing<'a>(
    old: &'a Files,
    new: &'a Files,
) -> impl Iterator<Item = (&'a OsString, Option<Mark>)> {
    let gone = old.keys().filter(|name| !new.contains_key(*name)).map(|name| (name, None));
    let changed = new.iter().filter(|(name, mark)| old.get(*name) != Some(mark));
    gone.chain(changed.map(|(name, mark)| (name, Some(*mark))))
}

/// A folder's time, its photos, videos and sidecars, and the folders in it
/// that are not hidden; nothing if it cannot be read.
pub(super) fn list(folder: &Path) -> Seen {
    let modified = fs::metadata(folder).and_then(|m| m.modified()).ok();
    let mut seen = Seen { modified, listed: Some(sin_imaging::clock::now()), ..Seen::default() };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        seen.take(&entry);
    }
    seen
}

pub(super) fn mark(facts: &fs::Metadata) -> Mark {
    (facts.len(), facts.modified().ok())
}

/// Whether the file says something of a photo, or of the albums.
pub(super) fn is_said(name: &OsStr) -> bool {
    is_sidecar(Path::new(name)) || [ALBUMS, SHARES].iter().any(|record| name == *record)
}

pub(super) fn hidden(name: &OsString) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || name == "@eaDir" || name.eq_ignore_ascii_case("$RECYCLE.BIN")
}

pub(super) fn is_photo(name: &OsString) -> bool {
    let extension = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default();
    MediaKind::from_extension(extension).is_some()
}

/// What is in a folder. The folders within a library's own are not followed.
pub(super) fn listed(folder: &Path) -> Seen {
    let seen = list(folder);
    if folder.ends_with(FOLDER) { Seen { folders: BTreeSet::new(), ..seen } } else { seen }
}
