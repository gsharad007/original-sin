//! What the file beside one of a Takeout says of it.

use std::path::PathBuf;

use sin_core::{ContentHash, Facts, Google};

use crate::clock::Changed;
use crate::export::is_bin;
use crate::keepsakes::Note;
use crate::listing::Item;
use crate::{beside, sidecar};

pub(super) fn noted(item: &Item, content: ContentHash, (file, text): (PathBuf, &str)) -> Note {
    let (photo, folder) = (item.relative.clone(), item.folder.clone());
    Note { photo, folder, content, file, told: beside::told(text) }
}

/// The facts of a Takeout file with what the file beside it says. With none,
/// one in the folder of the bin is in the bin.
pub(super) fn told(facts: Facts, item: &Item, beside: Option<&str>) -> Facts {
    let is_trashed = beside.is_none() && is_bin(&item.folder);
    let binned = || Google { is_trashed, ..Google::default() };
    let google = beside.map_or_else(binned, sidecar::parse);
    let google = (google != Google::default()).then(|| Box::new(google));
    Facts { google, modified: item.modified.map(Changed::second), ..facts }
}
