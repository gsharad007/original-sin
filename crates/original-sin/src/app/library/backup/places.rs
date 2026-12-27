//! Where each library is backed up, and the backups still to be made.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use super::Report;

/// A folder a library is backed up to, and when it last was in full, if ever: a
/// day, or its time too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub last: Option<String>,
}

/// A backup still to be made, and whether to compare every copy already
/// there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Due {
    pub library: PathBuf,
    pub folder: PathBuf,
    pub deep: bool,
}

/// Each library's backups, by the library's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backups {
    places: BTreeMap<PathBuf, Vec<Place>>,
    /// Whether to back up after every import.
    pub after_import: bool,
    waiting: VecDeque<Due>,
    /// How those before them went.
    said: Vec<String>,
}

impl Backups {
    pub(crate) fn of(&self, library: &Path) -> &[Place] {
        self.places.get(library).map_or(&[], Vec::as_slice)
    }

    /// The backup of the library to bring back from: the one made last.
    pub(crate) fn newest(&self, library: &Path) -> Option<&Place> {
        self.of(library).iter().max_by_key(|place| &place.last)
    }

    /// Each library with each of its backups.
    pub(crate) fn each(&self) -> impl Iterator<Item = (&PathBuf, &Place)> {
        let all = self.places.iter();
        all.flat_map(|(library, places)| places.iter().map(move |place| (library, place)))
    }

    /// Backs the library up there too, unless it already is.
    pub(crate) fn add(&mut self, library: PathBuf, place: Place) {
        let places = self.places.entry(library).or_default();
        if !places.iter().any(|known| known.folder == place.folder) {
            places.push(place);
        }
    }

    pub(super) fn forget(&mut self, library: &Path, folder: &Path) {
        self.places.entry(library.to_path_buf()).or_default().retain(|one| one.folder != folder);
        self.waiting.retain(|due| due.library != library || due.folder != folder);
    }

    /// The backups to make now, one after another, in place of any others.
    pub(super) fn line_up(&mut self, library: &Path, (folders, deep): (Vec<PathBuf>, bool)) {
        self.said.clear();
        let due = |folder| Due { library: library.to_path_buf(), folder, deep };
        self.waiting = folders.into_iter().map(due).collect();
    }

    /// Backs the library up to each of its folders once more after those
    /// under way, which may be past what is new.
    pub(super) fn again(&mut self, library: &Path) {
        let folders = self.of(library).iter().map(|place| place.folder.clone());
        let due = folders.map(|folder| Due { library: library.into(), folder, deep: false });
        let due: Vec<Due> = due.filter(|due| !self.waiting.contains(due)).collect();
        self.waiting.extend(due);
    }

    /// The next backup to make. One never made in full compares every copy
    /// already there too, as nothing has shown yet that they are right.
    pub(super) fn next(&mut self) -> Option<Due> {
        let due = self.waiting.pop_front()?;
        let is_new = |place: &&Place| place.folder == due.folder && place.last.is_none();
        let is_unproven = self.of(&due.library).iter().any(|place| is_new(&place));
        Some(Due { deep: due.deep || is_unproven, ..due })
    }

    /// Notes how a backup went, and tells how all since the first of them
    /// did, any that lacks something first. One the user stopped stops
    /// those after it.
    pub(super) fn note(&mut self, report: &Report, told: String) -> String {
        let is_whole = report.result.as_ref().is_ok_and(|s| !s.lost && s.failed.is_empty());
        match &report.result {
            Ok(summary) if summary.stopped => self.waiting.clear(),
            _ if is_whole => self.done(report),
            _ => {}
        }
        self.said.insert(if is_whole { self.said.len() } else { 0 }, told);
        self.said.join(" ")
    }

    /// Dates a backup made in full.
    fn done(&mut self, report: &Report) {
        let places = self.places.get_mut(&report.library).into_iter().flatten();
        for place in places.filter(|place| place.folder == report.folder) {
            place.last = Some(report.when.clone());
        }
    }
}
