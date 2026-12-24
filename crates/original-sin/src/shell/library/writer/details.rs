//! Writing what is said about photos, into them or beside them.

use std::path::Path;

use sin_library::away::Item;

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

/// Writes each photo's sidecar, or notes it for when its disk is back,
/// going on past any that fail, and says which failed.
pub(super) fn write_beside(
    root: &Path,
    scans: Option<&Path>,
    items: &[Item],
) -> Result<usize, String> {
    told(items.len(), &sin_library::away::write(root, scans, items))
}

/// How many photos were written, or which failed.
fn told(all: usize, failed: &[String]) -> Result<usize, String> {
    match failed {
        [] => Ok(all),
        [one] => Err(one.clone()),
        [first, rest @ ..] => Err(format!("{} photos, such as {first}", rest.len() + 1)),
    }
}
