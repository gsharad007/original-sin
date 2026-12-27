//! Opens a library for browsing: every photo, what the user said about it in
//! its sidecar, the library's albums, and any look-alike hashes worked out.
//! Photos in folders added to the library from elsewhere are known by their
//! full path.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Catalog, Entry};
use sin_core::Facts;
use sin_engine::{Cancel, Cancelled, Index, Memory, Progress, Reuse, Unreadable};

use crate::away::{self, Away, Keeping, Strays};
use crate::sidecar::{copies_in, load_albums, read_meta_of, read_meta_or, unread_records};
use sin_imaging::kept::Kept;
use sin_sight::looks::Looks;

/// A library as opened from disk.
#[derive(Debug, Default)]
pub struct Opened {
    /// Its photos and everything kept about them.
    pub catalog: Catalog,
    /// The files, the library's own records among them, that could not be
    /// read, and why.
    pub unreadable: Vec<Unreadable>,
    /// The folders added to the library, each with whether it is there: a
    /// disk not plugged in is still the library's.
    pub folders: Vec<(PathBuf, bool)>,
    /// How much was known from earlier.
    pub reuse: Reuse,
    /// Why what was read could not be kept for next time, if it could not.
    pub unkept: Option<String>,
}

/// The app's cache, and whether to read every file again in spite of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cached<'a> {
    /// The cache's folder, if there is one.
    pub folder: Option<&'a Path>,
    /// Whether to read every file again, changed or not.
    pub again: bool,
}

/// Where the scans of the photos are kept in the app's cache.
#[must_use]
pub fn scans(cache: &Path) -> PathBuf {
    cache.join("scans")
}

/// Opens the library at `root`: its catalog, edits and caches.
///
/// # Errors
///
/// Fails only when the opening is cancelled.
pub fn open(
    root: &Path,
    cached: Cached<'_>,
    cancel: &Cancel,
    report: &(dyn Fn(Progress) + Sync),
) -> Result<Opened, Cancelled> {
    let scans = cached.folder.map(scans);
    let scans = scans.as_deref();
    let memory = Memory { folder: scans, again: cached.again };
    let here = |folder: PathBuf| (folder.clone(), away::is_here(&folder, scans));
    let folders: Vec<(PathBuf, bool)> = crate::folders::load(root).into_iter().map(here).collect();
    let keeping = keeping(&folders, scans);
    let index = read(root, (&folders, memory), (cancel, report))?;
    let looks = cached.folder.map(Looks::load).unwrap_or_default();
    let away = Away::open(root, &folders, scans);
    let entries = entries(root, index.facts, (&looks, &away));
    noted(keeping, &entries);
    let mut catalog = Catalog::new(entries, load_albums(root));
    catalog.learn_pictures(looks.pictures().iter().map(|(photo, picture)| (*photo, *picture)));
    let Index { unreadable, reuse, unkept, .. } = index;
    Ok(Opened { catalog, unreadable, folders, reuse, unkept })
}

/// The way to stop the reading, and what is told how far it has got.
type Watched<'a> = (&'a Cancel, &'a (dyn Fn(Progress) + Sync));

/// The photos of the library and of the folders added to it, with what
/// waited for them written beside those that are back or turned up.
fn read(
    root: &Path,
    (folders, memory): (&[(PathBuf, bool)], Memory<'_>),
    (cancel, report): Watched<'_>,
) -> Result<Index, Cancelled> {
    let scans = memory.folder;
    let settled = away::settle(root, folders, scans);
    let strays = Strays::new(root, folders, (scans, settled.gone));
    let mut index = sin_engine::index(root, memory, cancel, report)?;
    index.unreadable.extend(settled.failed);
    read_added(&mut index, (folders, memory), (cancel, report))?;
    index.unreadable.extend(strays.settle(root, &index.facts));
    index.unreadable.extend(unread_records(root));
    Ok(index)
}

fn read_added(
    index: &mut Index,
    (folders, memory): (&[(PathBuf, bool)], Memory<'_>),
    (cancel, report): Watched<'_>,
) -> Result<(), Cancelled> {
    for (folder, here) in folders {
        let read = || sin_engine::index(folder, memory, cancel, report);
        let more = if *here { read()? } else { remembered(folder, memory.folder) };
        take_in(index, more, folder);
    }
    Ok(())
}

/// The photos of a folder that is not there, as it was last read.
fn remembered(folder: &Path, scans: Option<&Path>) -> Index {
    Index { facts: away::photos(folder, scans), ..Index::default() }
}

fn noted(keeping: Vec<Keeping>, entries: &[Entry]) {
    for keeping in keeping {
        // WHY: without notes, what was said is only not shown while the disk is away
        drop(keeping.finish(entries));
    }
}

/// The notes to make of each folder that is there.
fn keeping(folders: &[(PathBuf, bool)], scans: Option<&Path>) -> Vec<Keeping> {
    let here = folders.iter().filter(|(_, here)| *here);
    let kept = here.zip(scans.into_iter().cycle());
    kept.map(|((folder, _), scans)| Keeping::start(folder, scans)).collect()
}

/// Each photo with what its sidecar says, or with none what the photo
/// says of itself, then its virtual copies.
fn entries(root: &Path, facts: Vec<Facts>, (looks, away): (&Looks, &Away)) -> Vec<Entry> {
    let mut entries: Vec<Entry> = facts
        .into_par_iter()
        .map(|mut facts| {
            facts.visual = facts.visual.or_else(|| looks.get(facts.content));
            let said = facts.said.as_deref();
            let meta = if away.holds(&facts.path) {
                away.meta(&facts.path, said)
            } else {
                read_meta_or(root, &facts.path, said)
            };
            Entry::new(facts, meta)
        })
        .collect();
    let copies = [copies_of(root, &entries), away.copies(&entries)];
    entries.extend(copies.into_iter().flatten());
    entries
}

/// The virtual copies kept beside the photos, each with its own sidecar
/// read. Each folder is read once, whatever number of photos it holds.
fn copies_of(root: &Path, photos: &[Entry]) -> Vec<Entry> {
    let folders: HashSet<&Path> = photos.iter().map(Entry::folder).collect();
    let kept: Vec<(PathBuf, u16)> =
        folders.into_par_iter().flat_map_iter(|folder| copies_in(root, folder)).collect();
    let mut found: HashMap<PathBuf, Vec<u16>> = HashMap::new();
    for (photo, copy) in kept {
        found.entry(photo).or_default().push(copy);
    }
    let copied = photos.par_iter().filter_map(|photo| Some((photo, found.get(photo.path())?)));
    copied
        .flat_map_iter(|(photo, copies)| {
            copies.iter().map(|&copy| photo.copied(copy, read_meta_of(root, photo.path(), copy)))
        })
        .collect()
}

/// Adds what was found in an added folder, under its full path.
fn take_in(index: &mut Index, more: Index, folder: &Path) {
    index.reuse = std::mem::take(&mut index.reuse).with(more.reuse.within(folder));
    index.unkept = index.unkept.take().or(more.unkept);
    let placed = |facts: Facts| Facts { path: folder.join(&facts.path), ..facts };
    index.facts.extend(more.facts.into_iter().map(placed));
    let unread = |file: Unreadable| Unreadable { path: folder.join(&file.path), ..file };
    index.unreadable.extend(more.unreadable.into_iter().map(unread));
}
