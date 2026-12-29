//! What waited for photos that are gone once their disk is back, as when
//! they were moved or renamed on another computer. It is kept by what the
//! photos hold, and written beside them once they turn up again.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use sin_catalog::Meta;
use sin_core::Facts;
use sin_engine::Unreadable;

use super::notes::{self, Notes};
use super::{Added, photos};
use crate::sidecar::{read_meta, read_meta_of, write_meta_of};

/// What waited for a photo or virtual copy that is gone, and what to say
/// of it unless it turns up.
pub(super) type Gone = ((PathBuf, u16), Meta, Unreadable);

/// Where the photos that notes go by are.
type Found<'a> = HashMap<PathBuf, &'a Path>;

/// Photos gone from where they were, and what was held anywhere before.
#[derive(Default)]
pub(crate) struct Strays {
    gone: Vec<(PathBuf, Unreadable)>,
    before: HashMap<PathBuf, PathBuf>,
}

/// What the photos in these folders hold, by their full paths, as they
/// were last read.
fn contents(folders: &[PathBuf], scans: Option<&Path>) -> HashMap<PathBuf, PathBuf> {
    let read = folders.iter().flat_map(|folder| {
        photos(folder, scans).into_iter().map(|facts| (folder.join(&facts.path), held(&facts)))
    });
    read.collect()
}

/// What a photo holds, which its notes go by here.
fn held(facts: &Facts) -> PathBuf {
    facts.content.to_string().into()
}

/// Keeps what waited for photos gone from these folders. What a photo held
/// may not be known; then its path stands for it.
pub(super) fn set_aside(
    root: &Path,
    gone: &[Gone],
    (folders, scans): (&[PathBuf], Option<&Path>),
) -> io::Result<Vec<(PathBuf, Unreadable)>> {
    if gone.is_empty() {
        return Ok(Vec::new());
    }
    let contents = contents(folders, scans);
    let name = |path: &PathBuf| contents.get(path).unwrap_or(path).clone();
    let lines = gone.iter().map(|((path, copy), meta, _)| notes::line(&name(path), *copy, meta));
    notes::append(&notes::strays(root), &lines.collect::<String>())?;
    Ok(gone.iter().map(|((path, _), _, why)| (name(path), why.clone())).collect())
}

impl Strays {
    /// Notes which photos are known, before the folders are read again, to
    /// tell those that turn up.
    pub(crate) fn new(
        root: &Path,
        added: &[Added],
        (scans, gone): (Option<&Path>, Vec<(PathBuf, Unreadable)>),
    ) -> Self {
        if notes::read(&notes::strays(root)).is_empty() {
            return Self::default();
        }
        let folders: Vec<PathBuf> = added.iter().map(|(folder, _)| folder.clone()).collect();
        let own = photos(root, scans).into_iter().map(|facts| (facts.path.clone(), held(&facts)));
        let before = contents(&folders, scans).into_iter().chain(own).collect();
        Self { gone, before }
    }

    /// Writes what waited beside the photos that turned up; gives what
    /// could not be written, and the photos gone only now.
    pub(crate) fn settle(self, root: &Path, read: &[Facts]) -> Vec<Unreadable> {
        let (failed, unread) = notes::revise(&notes::strays(root), |waiting| {
            let found = self.found(root, fitting(waiting, read));
            let failed = write_found(root, waiting, &found);
            let gone = self.gone.iter().filter(|(name, _)| !found.contains_key(name));
            failed.into_iter().chain(gone.map(|(_, why)| why.clone())).collect::<Vec<_>>()
        });
        failed.into_iter().chain(unread).collect()
    }

    /// Of the photos that fit, those new where they are, or else those that
    /// nothing is said of, as after an opening that was stopped.
    fn found<'a>(&self, root: &Path, mut fit: Vec<(PathBuf, &'a Facts)>) -> Found<'a> {
        let is_new = |facts: &Facts| self.before.get(&facts.path) != Some(&held(facts));
        fit.retain(|(_, facts)| is_new(facts) || read_meta(root, &facts.path).is_empty());
        fit.sort_by_key(|(_, facts)| is_new(facts));
        fit.into_iter().map(|(name, facts)| (name, facts.path.as_path())).collect()
    }
}

/// The photos that waiting notes may be of, each after what those go by.
fn fitting<'a>(waiting: &Notes, read: &'a [Facts]) -> Vec<(PathBuf, &'a Facts)> {
    let wanted: HashSet<&Path> = waiting.keys().map(|(name, _)| name.as_path()).collect();
    let names = |facts: &'a Facts| [held(facts), facts.path.clone()].map(|name| (name, facts));
    read.iter().flat_map(names).filter(|(name, _)| wanted.contains(name.as_path())).collect()
}

/// Writes what waited for the photos that turned up, and keeps the rest;
/// gives what could not be written.
fn write_found(root: &Path, waiting: &mut Notes, found: &Found<'_>) -> Vec<Unreadable> {
    let mut failed = Vec::new();
    waiting.retain(|(name, copy), meta| {
        let why = found.get(name).map(|photo| beside(root, (photo, *copy), meta));
        let waits = why.as_ref().is_none_or(Option::is_some);
        failed.extend(why.flatten());
        waits
    });
    failed
}

/// Writes what waited beside the photo, with the tags and people said of
/// it there too; why, if that fails.
fn beside(root: &Path, (photo, copy): (&Path, u16), waited: &Meta) -> Option<Unreadable> {
    let there = read_meta_of(root, photo, copy);
    let written = write_meta_of(root, photo, copy, &waited.clone().merged(&there));
    written.err().map(|why| Unreadable::new(photo, &why))
}
