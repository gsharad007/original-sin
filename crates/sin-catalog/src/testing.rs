//! What several modules' tests build photos from.

use std::path::PathBuf;

use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};

use crate::entry::Entry;
use crate::meta::Meta;

/// A photo, `a.jpg`, taken at this second by the camera's clock.
pub(crate) fn taken_at(at: i64) -> Entry {
    let facts = Facts {
        local: Some(LocalSecond::from_unix(at)),
        ..Facts::bare(PathBuf::from("a.jpg"), MediaKind::Photo, ContentHash::from_bytes([0; 32]))
    };
    Entry::new(facts, Meta::default())
}
