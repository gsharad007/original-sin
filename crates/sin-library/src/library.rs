//! Opens a library for browsing: every photo, what the user said about it in
//! its sidecar, the library's albums, and any look-alike hashes worked out.
//! Photos in folders added to the library from elsewhere are known by their
//! full path.

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Catalog, Entry};
use sin_engine::{Cancel, Cancelled, Index, Progress, Unreadable};

use crate::looks::Looks;
use crate::sidecar::{load_albums, read_meta};

#[derive(Debug, Default)]
pub struct Opened {
    pub catalog: Catalog,
    pub unreadable: Vec<Unreadable>,
    /// The folders added to the library, each with whether it is there: a
    /// disk not plugged in is still the library's.
    pub folders: Vec<(PathBuf, bool)>,
}

/// Where the scans of the photos are kept in the app's cache.
pub fn scans(cache: &Path) -> PathBuf {
    cache.join("scans")
}

pub fn open(
    root: &Path,
    cache: Option<&Path>,
    cancel: &Cancel,
    report: &(dyn Fn(Progress) + Sync),
) -> Result<Opened, Cancelled> {
    let scans = cache.map(scans);
    let mut index = sin_engine::index(root, scans.as_deref(), cancel, report)?;
    let folders: Vec<(PathBuf, bool)> =
        crate::folders::load(root).into_iter().map(|f| (f.clone(), f.is_dir())).collect();
    for (folder, _) in folders.iter().filter(|(_, there)| *there) {
        let more = sin_engine::index(folder, scans.as_deref(), cancel, report)?;
        take_in(&mut index, more, folder);
    }
    let looks = cache.map(Looks::load).unwrap_or_default();
    let entries = index
        .facts
        .into_par_iter()
        .map(|mut facts| {
            facts.visual = facts.visual.or_else(|| looks.get(facts.content));
            let meta = read_meta(root, &facts.path);
            Entry::new(facts, meta)
        })
        .collect();
    let catalog = Catalog::new(entries, load_albums(root));
    Ok(Opened { catalog, unreadable: index.unreadable, folders })
}

/// Adds what was found in an added folder, under its full path.
fn take_in(index: &mut Index, more: Index, folder: &Path) {
    for mut facts in more.facts {
        facts.path = folder.join(&facts.path);
        index.facts.push(facts);
    }
    for mut unreadable in more.unreadable {
        unreadable.path = folder.join(&unreadable.path);
        index.unreadable.push(unreadable);
    }
}
