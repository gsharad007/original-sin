//! What the file beside one of a Takeout says of it.

use std::path::PathBuf;

use sin_core::{ContentHash, Facts, Google};

use crate::clock::Changed;
use crate::export::is_bin;
use crate::keepsakes::Note;
use crate::listing::Item;
use crate::{beside, sidecar};

/// How many seconds a Live Photo's clip may start from its picture.
const APART: u64 = 60;

/// A file beside one of a Takeout's.
pub(super) struct Found {
    pub file: PathBuf,
    pub text: String,
    /// Whether it is about that one, rather than about the picture it is the
    /// clip of.
    pub is_own: bool,
}

/// What is said of the file itself: what is said of a picture is noted with
/// that.
pub(super) fn noted(item: &Item, content: ContentHash, found: Found) -> Option<Note> {
    let Found { file, text, is_own } = found;
    let (photo, folder) = (item.relative.clone(), item.folder.clone());
    is_own.then(|| Note { photo, folder, content, file, told: beside::told(&text) })
}

/// The facts of a Takeout file with what the file beside it says. With none,
/// one in the folder of the bin is in the bin.
pub(super) fn told(facts: Facts, item: &Item, found: Option<&Found>) -> Facts {
    let google = found.map(|found| (sidecar::parse(&found.text), found.is_own));
    let google = google.filter(|(google, is_own)| *is_own || is_of_one_shot(&facts, google));
    let is_trashed = google.is_none() && is_bin(&item.folder);
    let google = google.map_or_else(|| Google { is_trashed, ..Google::default() }, |found| found.0);
    let google = (google != Google::default()).then(|| Box::new(google));
    Facts { google, modified: item.modified.map(Changed::second), ..facts }
}

/// Whether the clip may be of the picture Google says this of: one that says
/// when it was made was made then.
fn is_of_one_shot(clip: &Facts, google: &Google) -> bool {
    let times = clip.utc.zip(google.taken);
    times.is_none_or(|(clip, picture)| clip.unix().abs_diff(picture.unix()) <= APART)
}
