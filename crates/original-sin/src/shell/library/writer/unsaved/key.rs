//! What saves are of, which tells a later one of the same from the rest.

use std::path::{Path, PathBuf};

use sin_library::away::Item;

use super::Save;

/// What a save is of. A later one of the same takes its place.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Of {
    Photo(PathBuf, u16),
    Albums,
    Shares,
    /// What adds to all of these, so each such save counts, and goes last.
    Added(usize),
}

pub(super) type Key = (PathBuf, Of);

pub(super) fn name_of(of: &Of) -> PathBuf {
    if let Of::Photo(photo, _) = of { photo.clone() } else { "what is said".into() }
}

/// Whether a photo is gone from a folder that is there.
pub(super) fn is_gone(root: &Path, of: &Of) -> bool {
    let Of::Photo(photo, _) = of else { return false };
    let photo = root.join(photo);
    !photo.exists() && photo.parent().is_some_and(Path::is_dir)
}

/// What the save is of, for what is worth trying again; `kept` tells saves
/// that add to a library apart.
pub(super) fn keys(job: &Save, kept: usize) -> Vec<Key> {
    match job {
        Save::Meta(root, items, _) => items.iter().map(|item| photo(root, item)).collect(),
        Save::Albums(root, _) => vec![(root.clone(), Of::Albums)],
        Save::Shares(root, _) => vec![(root.clone(), Of::Shares)],
        Save::Updates(root, _) | Save::Gains(root, _) => vec![(root.clone(), Of::Added(kept))],
        Save::Cache(..) => Vec::new(),
    }
}

fn photo(root: &Path, (path, copy, _): &Item) -> Key {
    (root.into(), Of::Photo(path.clone(), *copy))
}

/// Whether the save adds to what the library says rather than takes the
/// place of it.
pub(super) const fn adds(job: &Save) -> bool {
    matches!(job, Save::Gains(..) | Save::Updates(..))
}
