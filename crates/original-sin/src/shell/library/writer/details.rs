//! Writing what is said about photos beside them.

use std::path::Path;

use sin_library::away::Item;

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
