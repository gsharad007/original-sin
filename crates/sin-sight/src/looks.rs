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

/// The visual hash of each photo looked at, by its content, kept in the
/// cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    known: HashMap<ContentHash, VisualHash>,
}

/// One line per photo: its content hash, then its visual hash in hex.
impl Kept for Looks {
    const FILE: &'static str = "looks.tsv";

    fn read(text: &str) -> Self {
        let known = text
            .lines()
            .filter_map(|line| {
                let (content, bits) = line.split_once('\t')?;
                Some((
                    ContentHash::parse_hex(content)?,
                    VisualHash::from_bits(u64::from_str_radix(bits, 16).ok()?),
                ))
            })
            .collect();
        Self { known }
    }

    fn text(&self) -> Result<String, std::fmt::Error> {
        self.known.iter().try_fold(String::new(), |mut out, (content, looks)| {
            writeln!(out, "{content}\t{:016x}", looks.bits()).map(|()| out)
        })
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

#[cfg(test)]
mod tests;
