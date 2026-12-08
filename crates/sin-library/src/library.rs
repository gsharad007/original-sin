//! Opens a library for browsing: every photo, what the user said about it in
//! its sidecar, the library's albums, and any look-alike hashes worked out.

use std::path::Path;

use rayon::prelude::*;
use sin_catalog::{Catalog, Entry};
use sin_engine::{Cancel, Cancelled, Progress, Unreadable};

use crate::looks::Looks;
use crate::sidecar::{load_albums, read_meta};

#[derive(Debug, Default)]
pub struct Opened {
    pub catalog: Catalog,
    pub unreadable: Vec<Unreadable>,
}

pub fn open(
    root: &Path,
    cache: Option<&Path>,
    cancel: &Cancel,
    report: &(dyn Fn(Progress) + Sync),
) -> Result<Opened, Cancelled> {
    let index = sin_engine::index(root, cache.map(|c| c.join("scans")).as_deref(), cancel, report)?;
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
    Ok(Opened { catalog: Catalog::new(entries, load_albums(root)), unreadable: index.unreadable })
}
