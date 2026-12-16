//! Reads one folder on its own, for browsing a library rather than merging into it.

use std::collections::HashMap;
use std::path::Path;

use sin_core::{Facts, UtcSecond};

use crate::cancel::{Cancel, Cancelled};
use crate::listing::Item;
use crate::progress::{Phase, Progress, Report};
use crate::read::{Side, Source};
use crate::scan::Listed;
use crate::source::is_zip;
use crate::unreadable::Unreadable;

/// What reading one folder found.
#[derive(Debug, Default)]
pub struct Index {
    /// The facts of each photo and video read.
    pub facts: Vec<Facts>,
    /// The files that could not be read, and why.
    pub unreadable: Vec<Unreadable>,
}

/// Zips, hidden folders (`.picasaoriginals`, `.thumbnails`) and NAS thumbnail
/// folders hold copies, not photos to browse.
fn is_browsable(item: &Item) -> bool {
    let hidden = item.relative.parent().into_iter().flat_map(Path::components).any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name.starts_with('.') || name == "@eaDir" || name.eq_ignore_ascii_case("$RECYCLE.BIN")
    });
    !hidden && !item.relative.ancestors().skip(1).any(is_zip)
}

/// Every photo and video under `root`, with what its bytes say. Zips and
/// hidden folders are skipped: a library is browsed as plain files. Results are cached by size
/// and modification time, like a scan.
///
/// # Errors
///
/// Fails only when the indexing is cancelled.
pub fn index(
    root: &Path,
    cache_folder: Option<&Path>,
    cancel: &Cancel,
    report: Report<'_>,
) -> Result<Index, Cancelled> {
    report(Progress { phase: Phase::Listing, done: 0, total: 0 });
    let mut listed = Listed::open(root, cache_folder);
    listed.listing.media.retain(is_browsable);
    let source = Source {
        phase: Phase::ReadingLibrary,
        side: Side::Library,
        root,
        listing: &listed.listing,
        cache: &listed.cache,
    };
    let mut read = source.read(cancel, report)?;
    listed.remember(&read.facts);
    stamp(&mut read.facts, &listed.listing.media);
    let unreadable = [std::mem::take(&mut listed.listing.unreadable), read.unreadable].concat();
    Ok(Index { facts: read.facts, unreadable })
}

fn stamp(facts: &mut [Facts], items: &[Item]) {
    let modified: HashMap<&Path, Option<UtcSecond>> =
        items.iter().map(|item| (item.relative.as_path(), item.modified)).collect();
    for fact in facts {
        fact.modified = modified.get(fact.path.as_path()).copied().flatten();
    }
}
