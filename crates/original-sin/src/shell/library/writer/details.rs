//! Writing what is said about photos, into them or beside them.

use std::path::{Path, PathBuf};

use sin_catalog::Meta;
use sin_library::write_meta_of;

use crate::app::library::writeback::Items;

/// Writes each photo's details into it, going on past any that fail, and
/// says which failed.
pub(super) fn write_into(
    root: &Path,
    items: &Items,
    scans: Option<&Path>,
) -> Result<usize, String> {
    let failed: Vec<String> = items
        .iter()
        .filter_map(|(path, first, meta)| {
            sin_output::writeback::write_into(root, path, meta, (*first, scans)).err()
        })
        .collect();
    match failed.as_slice() {
        [] => Ok(items.len()),
        [one] => Err(format!("into the photo {one}")),
        [first, rest @ ..] => Err(format!("into {} photos, such as {first}", rest.len() + 1)),
    }
}

/// Writes each photo's sidecar, going on past any that fail, and says
/// which failed.
pub(super) fn write_beside(root: &Path, items: &[(PathBuf, u16, Meta)]) -> Result<usize, String> {
    let failed: Vec<String> = items
        .iter()
        .filter_map(|(relative, copy, meta)| {
            let written = write_meta_of(root, relative, *copy, meta);
            written.err().map(|why| format!("{}: {why}", relative.display()))
        })
        .collect();
    told(items.len(), &failed)
}

/// How many photos were written, or which failed.
fn told(all: usize, failed: &[String]) -> Result<usize, String> {
    match failed {
        [] => Ok(all),
        [one] => Err(one.clone()),
        [first, rest @ ..] => Err(format!("{} photos, such as {first}", rest.len() + 1)),
    }
}
