//! Look-alike hashes for finding similar photos, worked out from thumbnails
//! and remembered by content hash.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sin_core::{ContentHash, VisualHash};
use sin_engine::{Cancel, Cancelled};

use sin_imaging::kept::Kept;
use sin_imaging::kept::each_photo;
use sin_imaging::picture::{looks_of, thumbnail};

/// The visual hash of each photo looked at, by its content, and the hash
/// of the picture of each compared with a copy, kept in the cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    known: HashMap<ContentHash, VisualHash>,
    pictures: HashMap<ContentHash, ContentHash>,
}

/// What a picture's hash comes after. An equals sign alone led those that
/// left out what a file keeps with its picture, which are worked out anew.
const PICTURE: &str = "=+";

/// One line per photo: its content hash, then its visual hash in hex; and
/// one with the hash of its picture.
impl Kept for Looks {
    const FILE: &'static str = "looks.tsv";

    fn read(text: &str) -> Self {
        let lines = text.lines().filter_map(|line| line.split_once('\t'));
        let told = lines.filter_map(|(photo, told)| Some((ContentHash::parse_hex(photo)?, told)));
        let look = |bits| u64::from_str_radix(bits, 16).ok().map(VisualHash::from_bits);
        let picture = |hash: &str| hash.strip_prefix(PICTURE).and_then(ContentHash::parse_hex);
        Self {
            known: told.clone().filter_map(|(photo, told)| Some((photo, look(told)?))).collect(),
            pictures: told.filter_map(|(photo, told)| Some((photo, picture(told)?))).collect(),
        }
    }

    fn text(&self) -> Result<String, std::fmt::Error> {
        let mut out = String::new();
        for (content, looks) in &self.known {
            writeln!(out, "{content}\t{:016x}", looks.bits())?;
        }
        for (content, picture) in &self.pictures {
            writeln!(out, "{content}\t{PICTURE}{picture}")?;
        }
        Ok(out)
    }
}

impl Looks {
    /// The visual hash of the photo with this content, if it was looked at.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<VisualHash> {
        self.known.get(&content).copied()
    }

    /// How many photos have been looked at.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been looked at.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// The hash of the picture of each photo compared with a copy.
    #[must_use]
    pub const fn pictures(&self) -> &HashMap<ContentHash, ContentHash> {
        &self.pictures
    }

    /// Adds the hashes of some photos' pictures.
    pub fn see_pictures(&mut self, found: impl IntoIterator<Item = (ContentHash, ContentHash)>) {
        self.pictures.extend(found);
    }

    /// Adds the hashes of some photos, replacing what was known of them.
    pub fn extend(&mut self, found: impl IntoIterator<Item = (ContentHash, VisualHash)>) {
        self.known.extend(found);
    }
}

/// Works out the hashes of photos that have none yet.
///
/// # Errors
///
/// Fails only when the work is cancelled.
pub fn analyse(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    cache: Option<&Path>,
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, VisualHash)>, Cancelled> {
    each_photo(photos, (cancel, report), |relative, content| {
        thumbnail(root, relative, content, cache).map(|t| looks_of(&t))
    })
}

/// The hash of each photo's picture, read from the photos themselves; for
/// kinds of file whose pictures cannot be told from what is said of them,
/// the file's own, which no other file shares.
///
/// # Errors
///
/// Fails only when the work is cancelled.
pub fn pictures(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    cancel: &Cancel,
) -> Result<Vec<(ContentHash, ContentHash)>, Cancelled> {
    each_photo(photos, (cancel, &|_, _| {}), |relative, content| {
        let bytes = std::fs::read(root.join(relative)).ok()?;
        Some(sin_engine::picture_hash(&bytes).unwrap_or(content))
    })
}

#[cfg(test)]
mod tests;
