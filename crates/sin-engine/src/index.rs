//! Reads one folder on its own, for browsing a library rather than merging into it.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use sin_core::{Facts, UtcSecond, is_tucked_away};

use crate::cache::{Cache, file_for};
use crate::cancel::{Cancel, Cancelled};
use crate::clock::Changed;
use crate::listed::Listed;
use crate::listing::{Item, these};
use crate::progress::{Phase, Progress, Report};
use crate::read::{Reuse, Side, Source};
use crate::unreadable::Unreadable;

/// What reading one folder found.
#[derive(Debug, Default)]
pub struct Index {
    /// The facts of each photo and video read.
    pub facts: Vec<Facts>,
    /// The files that could not be read, and why.
    pub unreadable: Vec<Unreadable>,
    /// How much was known from earlier.
    pub reuse: Reuse,
    /// Why what was read could not be kept for next time, if it could not.
    pub unkept: Option<String>,
}

/// What was read before, and what becomes of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory<'a> {
    /// The folder it is kept in; none keeps nothing.
    pub folder: Option<&'a Path>,
    /// Whether to read every file again, changed or not.
    pub again: bool,
}

pub(crate) fn is_browsable(item: &Item) -> bool {
    !is_tucked_away(&item.relative)
}

/// Every photo and video under `root`, with what its bytes say. Zips and
/// hidden folders are skipped: a library is browsed as plain files. What was
/// read is kept by size and modification time, like a scan.
///
/// # Errors
///
/// Fails only when the indexing is cancelled.
pub fn index(
    root: &Path,
    memory: Memory<'_>,
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<Index, Cancelled> {
    report(Progress { phase: Phase::Listing, done: 0, total: 0 });
    let kept = memory.folder.map(|folder| scan_file(root, folder));
    let mut listed = Listed::open(root, kept).browsed();
    let source = Source {
        phase: Phase::ReadingLibrary,
        side: Side::Library,
        root,
        listing: &listed.listing,
        cache: &listed.cache,
        again: memory.again,
        look: None,
    };
    let mut read = source.read(cancel, report)?;
    let unkept = listed.remember(&read.facts);
    stamp(&mut read.facts, &listed.listing.media);
    let unreadable = [std::mem::take(&mut listed.listing.unreadable), read.unreadable].concat();
    Ok(Index { facts: read.facts, unreadable, reuse: read.reuse, unkept })
}

/// The file in `cache_folder` that keeps what reading `root` found.
#[must_use]
pub fn scan_file(root: &Path, cache_folder: &Path) -> PathBuf {
    file_for(cache_folder, root)
}

/// What [`index`] last found under `root`, from its cache alone: for a
/// folder on a disk that is not there now.
#[must_use]
pub fn remembered(root: &Path, cache_folder: &Path) -> Vec<Facts> {
    let mut items = Cache::load(Some(&scan_file(root, cache_folder))).items();
    items.retain(|(item, _)| is_browsable(item));
    let mut facts: Vec<Facts> = items.into_iter().map(|(_, facts)| facts).collect();
    facts.sort_by(|a, b| a.path.cmp(&b.path));
    facts
}

/// What these photos under `root` hold now: from the cache for each that is
/// as [`index`] last found it, read again for any other. One that is not
/// there is left out.
#[must_use]
pub fn held_now(root: &Path, cache_folder: &Path, photos: &[PathBuf]) -> Vec<Facts> {
    let source = Source {
        phase: Phase::ReadingLibrary,
        side: Side::Library,
        root,
        listing: &these(root, photos),
        cache: &Cache::load(Some(&scan_file(root, cache_folder))),
        again: false,
        look: None,
    };
    source.read(&Cancel::default(), &|_| {}).map(|read| read.facts).unwrap_or_default()
}

/// Keeps what was read of files that the app gave other places in `root`,
/// each from where it was to where it is, so that none is read again for it.
///
/// # Errors
///
/// Fails when it cannot be written; the files are then read again.
pub fn moved(root: &Path, cache_folder: &Path, files: &[(PathBuf, PathBuf)]) -> io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let file = scan_file(root, cache_folder);
    let mut cache = Cache::load(Some(&file));
    if cache.moved(files) { cache.save(&file) } else { Ok(()) }
}

/// Keeps what was read of copies as they were checked, so that the library
/// need not read them again. Nothing is kept beside what an older version
/// left, which the next scan replaces.
pub(crate) fn copied(file: &Path, copies: &[(Item, Facts)]) -> io::Result<()> {
    let before = Cache::load(Some(file));
    before.with(copies).map_or(Ok(()), |cache| cache.save(file))
}

fn stamp(facts: &mut [Facts], items: &[Item]) {
    let second = |item: &Item| item.modified.map(Changed::second);
    let modified: HashMap<&Path, Option<UtcSecond>> =
        items.iter().map(|item| (item.relative.as_path(), second(item))).collect();
    for fact in facts {
        fact.modified = modified.get(fact.path.as_path()).copied().flatten();
    }
}
