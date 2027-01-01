//! What is said of photos in a folder that is not there waits until it is
//! back, then is written beside them.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::mem;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::Meta;
use sin_engine::Unreadable;

use super::notes::{self, Notes};
use super::replaced::replaced;
use super::strays::{self, Gone};
use super::{Added, Item, is_here};
use crate::folders;
use crate::sidecar::{read_meta_of, write_meta_of};

/// What could not be written, and why.
pub type Failed = (Item, String);

/// Writes what is said of each photo beside it, or notes it for when its
/// folder is back; gives what could not be written.
#[must_use]
pub fn write(root: &Path, scans: Option<&Path>, items: &[Item]) -> Vec<Failed> {
    let (here, away) = split(root, scans, items);
    let (waiting, now): (Vec<&Item>, _) =
        items.iter().partition(|(path, ..)| is_within(path, &away));
    let write = |item: &Item| write_one(root, item);
    let mut failed = side_by_side(now.iter().map(|item| (item.0.as_path(), *item)), write);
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

/// Does this with each photo's own, many at a time. Photos that may share
/// a sidecar, as a raw photo and its JPEG do, go one after another.
pub(crate) fn side_by_side<'a, T: Send, U: Send>(
    items: impl Iterator<Item = (&'a Path, T)>,
    each: impl Fn(T) -> Option<U> + Sync,
) -> Vec<U> {
    let mut sharing: BTreeMap<String, Vec<T>> = BTreeMap::new();
    for (path, item) in items {
        let name = path.with_extension("").to_string_lossy().to_lowercase();
        sharing.entry(name).or_default().push(item);
    }
    let in_turn = |(_, items): (_, Vec<T>)| items.into_iter().filter_map(&each);
    sharing.into_par_iter().flat_map_iter(in_turn).collect()
}

fn write_one(root: &Path, item @ (path, copy, meta): &Item) -> Option<Failed> {
    let why = write_meta_of(root, path, *copy, meta).err()?;
    Some((item.clone(), why.to_string()))
}

/// Adds what was written to the notes of the folders it was written in.
fn note(scans: Option<&Path>, folders: &[PathBuf], written: &[&Item]) {
    for (folder, scans) in folders.iter().zip(scans.into_iter().cycle()) {
        let within = written.iter().copied().filter(|(path, ..)| path.starts_with(folder));
        // WHY: notes not kept now are made again when the library is next opened
        drop(notes::append(&notes::of_folder(folder, scans), &lines(within)));
    }
}

fn wait(root: &Path, items: &[&Item]) -> Vec<Failed> {
    let noted = notes::append(&notes::waiting(root), &lines(items.iter().copied()));
    let Err(why) = noted else { return Vec::new() };
    items.iter().map(|item| ((*item).clone(), why.to_string())).collect()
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
    let back = added.iter().filter(|(_, here)| *here).map(|(folder, _)| folder.clone());
    let back: Vec<PathBuf> = back.collect();
    if back.is_empty() { Settled::default() } else { write_waited(root, (&back, scans)) }
}

fn write_waited(root: &Path, back: Back<'_>) -> Settled {
    let put_back = |waiting: &mut Notes| put_back(root, waiting, back);
    let (mut settled, unread) = notes::revise(&notes::waiting(root), put_back);
    settled.failed.extend(unread);
    settled
}

/// Folders that are back, and where their scans are kept.
type Back<'a> = (&'a [PathBuf], Option<&'a Path>);

/// Writes what waited beside its photos, and keeps what still waits: that
/// for other folders, and what could not be written. What waited for a
/// photo gone from a folder that is there, or whose name another has, is
/// set aside until it turns up.
fn put_back(root: &Path, waiting: &mut Notes, (back, scans): Back<'_>) -> Settled {
    let waited = mem::take(waiting).into_iter();
    let (now, mut later): (Notes, Notes) = waited.partition(|((path, _), _)| is_within(path, back));
    let (known, others) = (notes::of_folders(back, scans), others(&now, (back, scans)));
    let now: Vec<((PathBuf, u16), Meta)> = now.into_iter().collect();
    let failed =
        side_by_side(now.iter().map(|item| (item.0.0.as_path(), item)), |(photo, meta)| {
            let other = others.contains(&photo.0).then(|| io::Error::other(REPLACED));
            let why = other.or_else(|| write_back(root, (photo, meta), &known).err())?;
            Some((photo.clone(), meta.clone(), Unreadable::new(photo.0.clone(), &why)))
        });
    let (gone, mut failed): (Vec<Gone>, Vec<Gone>) = failed
        .into_iter()
        .partition(|((photo, _), ..)| others.contains(photo) || is_gone(photo, (back, scans)));
    let gone = strays::set_aside(root, &gone, (back, scans)).unwrap_or_else(|_| {
        failed.extend(gone);
        Vec::new()
    });
    later.extend(failed.iter().map(|(photo, meta, _)| (photo.clone(), meta.clone())));
    *waiting = later;
    Settled { failed: failed.into_iter().map(|(.., why)| why).collect(), gone }
}

/// Why what waited for a photo is not written beside what has its name now.
const REPLACED: &str = "another photo has its name now; what was said of the one before is kept \
    until that turns up";

/// The photos that are not those something waits for, but others.
fn others(waited: &Notes, back: Back<'_>) -> HashSet<PathBuf> {
    replaced(waited.keys().map(|(photo, _)| photo), back)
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
