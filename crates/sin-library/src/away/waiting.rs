//! What is said of photos in a folder that is not there waits until it is
//! back, then is written beside them.

use std::io;
use std::path::{Path, PathBuf};

use sin_catalog::Meta;
use sin_engine::Unreadable;

use super::notes::{self, Notes};
use super::strays::{self, Gone};
use super::{Added, Item, is_here};
use crate::folders;
use crate::sidecar::{read_meta_of, write_meta_of};

/// Writes what is said of each photo beside it, or notes it for when its
/// folder is back; gives what could not be written, and why.
#[must_use]
pub fn write(root: &Path, scans: Option<&Path>, items: &[Item]) -> Vec<String> {
    let (here, away) = split(root, scans, items);
    let (waiting, now): (Vec<&Item>, _) =
        items.iter().partition(|(path, ..)| is_within(path, &away));
    let mut failed: Vec<String> = now.iter().filter_map(|item| write_one(root, item)).collect();
    note(scans, &here, &now);
    failed.extend(wait(root, &waiting));
    failed
}

/// The folders that can be written in, and those that cannot yet: not
/// there, or only just back, with what waits still to be written first.
fn split(root: &Path, scans: Option<&Path>, items: &[Item]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    if items.iter().all(|(path, ..)| path.is_relative()) {
        return (Vec::new(), Vec::new());
    }
    let (added, waiting) = (folders::load(root), notes::read(&notes::waiting(root)));
    let waits = |folder: &Path| waiting.keys().any(|(path, _)| path.starts_with(folder));
    added.into_iter().partition(|folder| is_here(folder, scans) && !waits(folder))
}

fn is_within(path: &Path, folders: &[PathBuf]) -> bool {
    folders.iter().any(|folder| path.starts_with(folder))
}

fn write_one(root: &Path, (path, copy, meta): &Item) -> Option<String> {
    failure(path, write_meta_of(root, path, *copy, meta))
}

fn failure(path: &Path, written: io::Result<()>) -> Option<String> {
    written.err().map(|why| format!("{}: {why}", path.display()))
}

/// Adds what was written to the notes of the folders it was written in.
fn note(scans: Option<&Path>, folders: &[PathBuf], written: &[&Item]) {
    for (folder, scans) in folders.iter().zip(scans.into_iter().cycle()) {
        let within = written.iter().copied().filter(|(path, ..)| path.starts_with(folder));
        // WHY: notes not kept now are made again when the library is next opened
        drop(notes::append(&notes::of_folder(folder, scans), &lines(within)));
    }
}

fn wait(root: &Path, items: &[&Item]) -> Option<String> {
    let noted = notes::append(&notes::waiting(root), &lines(items.iter().copied()));
    items.first().and_then(|(path, ..)| failure(path, noted))
}

fn lines<'a>(items: impl Iterator<Item = &'a Item>) -> String {
    items.map(|(path, copy, meta)| notes::line(path, *copy, meta)).collect()
}

/// How writing what waited went.
#[derive(Debug, Default)]
pub(crate) struct Settled {
    /// What could not be written, and so goes on waiting.
    pub(crate) failed: Vec<Unreadable>,
    /// The photos that are gone, after what their notes are kept under.
    pub(crate) gone: Vec<(PathBuf, Unreadable)>,
}

/// Writes what waited for folders that are back.
pub(crate) fn settle(root: &Path, added: &[Added], scans: Option<&Path>) -> Settled {
    let back: Vec<PathBuf> =
        added.iter().filter(|(_, here)| *here).map(|(folder, _)| folder.clone()).collect();
    let file = notes::waiting(root);
    if back.is_empty() || !file.exists() {
        Settled::default()
    } else {
        put_back(root, &file, (&back, scans))
    }
}

/// Folders that are back, and where their scans are kept.
type Back<'a> = (&'a [PathBuf], Option<&'a Path>);

/// Writes what waited beside its photos, and keeps what still waits: that
/// for other folders, and what could not be written. What waited for a
/// photo gone from a folder that is there is set aside until it turns up.
fn put_back(root: &Path, file: &Path, (back, scans): Back<'_>) -> Settled {
    let _writing = notes::writing(file);
    let waited = notes::read(file).into_iter();
    let (now, mut later): (Notes, Notes) = waited.partition(|((path, _), _)| is_within(path, back));
    let known = notes::of_folders(back, scans);
    let failed = now.into_iter().filter_map(|(photo, meta)| {
        let why = write_back(root, (&photo, &meta), &known).err()?;
        Some((photo.clone(), meta, Unreadable::new(photo.0, &why)))
    });
    let (gone, mut failed): (Vec<Gone>, Vec<Gone>) =
        failed.partition(|((photo, _), ..)| is_gone(photo, (back, scans)));
    let gone = strays::set_aside(root, &gone, (back, scans)).unwrap_or_else(|_| {
        failed.extend(gone);
        Vec::new()
    });
    later.extend(failed.iter().map(|(photo, meta, _)| (photo.clone(), meta.clone())));
    notes::keep(file, &later);
    Settled { failed: failed.into_iter().map(|(.., why)| why).collect(), gone }
}

/// Whether the photo is gone, rather than its folder once more.
fn is_gone(photo: &Path, (back, scans): Back<'_>) -> bool {
    let folder = back.iter().find(|folder| photo.starts_with(folder));
    !photo.exists() && folder.is_some_and(|folder| is_here(folder, scans))
}

fn write_back(
    root: &Path,
    (photo, meta): (&(PathBuf, u16), &Meta),
    known: &Notes,
) -> io::Result<()> {
    let there = read_meta_of(root, &photo.0, photo.1);
    write_meta_of(root, &photo.0, photo.1, &reconciled(meta, &there, known.get(photo)))
}

/// What waited, with the tags and people of the photo's sidecar too if
/// that was changed meanwhile, as on another computer.
fn reconciled(waited: &Meta, there: &Meta, known: Option<&Meta>) -> Meta {
    let changed = known.is_some_and(|was| was != there);
    if changed { waited.clone().merged(there) } else { waited.clone() }
}
