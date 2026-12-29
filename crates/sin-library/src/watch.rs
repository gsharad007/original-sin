//! Noticing what other programs do in a library's folders while it is open,
//! without a file system hook: photos added, changed or taken away, and
//! sidecars written.
//!
//! Each look reads the modification time of every folder, and lists again
//! those that changed. A folder's time changes when a file in it is made,
//! renamed or removed, not when one is written into, so each look also lists
//! some of the other folders, comparing the size and time of every file; all
//! of them come round in turn, and [`Watch::look_everywhere`] takes them all
//! at once.
//!
//! Once photos change, the folders they changed in are watched closely, file
//! by file, until two looks in a row find the same files at the same sizes:
//! then a copy in progress has finished. A sidecar too is told of only once
//! it stays the same. Hidden folders are skipped, as the library skips them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::Bound;
use std::path::{Path, PathBuf};

use crate::sidecar::FOLDER;

mod seen;

use seen::{Files, Mark, Seen, differing, list, listed, mark};

/// How many files a look compares, at least, of folders that say nothing
/// changed in them.
const SHARE: usize = 2000;

/// What changed since it was last told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    /// Whether photos came, went or were written over.
    pub photos: bool,
    /// The sidecars made, written or taken away, and the library's own
    /// records of its albums.
    pub sidecars: Vec<PathBuf>,
}

/// What is known about every folder under the watched ones.
#[derive(Debug, Default)]
pub struct Watch {
    folders: BTreeMap<PathBuf, Seen>,
    /// Folders whose photos changed, watched until their files settle.
    changed: BTreeSet<PathBuf>,
    settling: Option<BTreeMap<PathBuf, Files>>,
    /// Sidecars that changed, each as it was last seen.
    sidecars: BTreeMap<PathBuf, Option<Mark>>,
    /// The folder last compared in turn.
    turn: PathBuf,
}

impl Watch {
    /// Starts watching these folders and every folder under them. A folder
    /// that is not there, such as a disk not plugged in, is watched for.
    #[must_use]
    pub fn new(roots: &[PathBuf]) -> Self {
        let mut watch = Self::default();
        for root in roots {
            watch.walk(root);
            let own = root.join(FOLDER);
            watch.folders.insert(own.clone(), listed(&own));
        }
        watch.changed.clear();
        watch
    }

    /// Looks again, and tells what changed and has stopped changing.
    pub fn look(&mut self) -> News {
        let mut listed = self.stale();
        listed.extend(self.next_in_turn());
        self.look_in(&listed)
    }

    /// Looks again at every file, as when the user is back from another
    /// program.
    pub fn look_everywhere(&mut self) -> News {
        let all = self.folders.keys().cloned().collect();
        self.look_in(&all)
    }

    fn look_in(&mut self, folders: &BTreeSet<PathBuf>) -> News {
        let waited = std::mem::take(&mut self.sidecars);
        for folder in folders {
            self.relist(folder);
        }
        News { photos: self.settled(), sidecars: self.settled_sidecars(waited) }
    }

    /// The folders whose time says something changed in them.
    fn stale(&self) -> BTreeSet<PathBuf> {
        let is_stale = |(folder, seen): &(&PathBuf, &Seen)| {
            seen.stale(fs::metadata(folder).and_then(|m| m.modified()).ok())
        };
        self.folders.iter().filter(is_stale).map(|(folder, _)| folder.clone()).collect()
    }

    /// The next folders to compare whatever their times say, enough to hold
    /// [`SHARE`] files.
    fn next_in_turn(&mut self) -> Vec<PathBuf> {
        let after = (Bound::Excluded(self.turn.clone()), Bound::Unbounded);
        let ahead = self.folders.range(after);
        let around = ahead.chain(&self.folders).take(self.folders.len());
        let mut files = 0;
        let share = around.take_while(|(_, seen)| {
            let is_wanted = files < SHARE;
            files += seen.files();
            is_wanted
        });
        let share: Vec<PathBuf> = share.map(|(folder, _)| folder.clone()).collect();
        self.turn = share.last().unwrap_or(&self.turn).clone();
        share
    }

    fn settled(&mut self) -> bool {
        if self.changed.is_empty() {
            return false;
        }
        let photos = |folder: &PathBuf| (folder.clone(), list(folder).photos);
        let now = self.changed.iter().map(photos).collect();
        if self.settling.as_ref() == Some(&now) {
            self.changed.clear();
            self.settling = None;
            true
        } else {
            self.settling = Some(now);
            false
        }
    }

    /// The sidecars that changed before this look and did not in it; the
    /// others wait for the next.
    fn settled_sidecars(&mut self, waited: BTreeMap<PathBuf, Option<Mark>>) -> Vec<PathBuf> {
        let mut settled = BTreeMap::new();
        for (sidecar, before) in waited {
            let now = fs::metadata(&sidecar).ok().map(|facts| mark(&facts));
            self.sidecars.remove(&sidecar);
            let to = if now == before { &mut settled } else { &mut self.sidecars };
            to.insert(sidecar, now);
        }
        settled.into_keys().collect()
    }

    /// Takes in a folder and every folder under it.
    fn walk(&mut self, root: &Path) {
        let mut waiting = vec![root.to_path_buf()];
        while let Some(folder) = waiting.pop() {
            let seen = list(&folder);
            waiting.extend(seen.folders.iter().cloned());
            self.changed.extend((!seen.photos.is_empty()).then(|| folder.clone()));
            self.folders.insert(folder, seen);
        }
    }

    /// Lists a folder again, noting whether its photos and sidecars changed,
    /// and takes in the folders made in it and lets go of those taken away.
    fn relist(&mut self, folder: &Path) {
        // WHY: a folder may have gone with the one it was in
        let Some(old) = self.folders.remove(folder) else { return };
        let seen = listed(folder);
        self.changed.extend((old.photos != seen.photos).then(|| folder.to_path_buf()));
        let sidecars = differing(&old.sidecars, &seen.sidecars);
        self.sidecars.extend(sidecars.map(|(name, now)| (folder.join(name), now)));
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

#[cfg(test)]
mod tests;
