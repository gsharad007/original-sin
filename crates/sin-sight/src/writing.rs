//! Words written in photos, as words to search by.
//!
//! Each photo is read once, at a size big enough for a sign across a
//! street, and the words are remembered by content hash in the cache, so
//! a moved or renamed photo is not read again. Nothing goes into the
//! sidecars: the words are the model's reading, not the user's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sin_core::ContentHash;
use sin_engine::{Cancel, Cancelled};
use sin_text::Reader;

use sin_imaging::kept::Kept;
use sin_imaging::kept::each_photo;
use sin_imaging::picture::base;

/// Photos are read at this size: the finder looks at less, but each line
/// it finds is read from the picture at this size.
const READING_SIDE: u32 = 1280;

/// Every photo read so far, with the words written in it, largest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writing {
    known: HashMap<ContentHash, Vec<String>>,
}

/// One line per photo: its content hash, then a field for each word. A
/// photo with nothing written in it has no fields.
impl Kept for Writing {
    const FILE: &'static str = "writing.tsv";

    fn text(&self) -> Result<String, std::fmt::Error> {
        let lines = self.known.iter().map(|(content, words)| {
            std::iter::once(content.to_string()).chain(words.iter().cloned()).collect::<Vec<_>>()
        });
        Ok(lines.map(|fields| fields.join("\t") + "\n").collect())
    }

    fn read(text: &str) -> Self {
        Self { known: text.lines().filter_map(parse_line).collect() }
    }
}

impl Writing {
    /// The words written in a photo; none if it was never read.
    #[must_use]
    pub fn words(&self, content: ContentHash) -> Vec<String> {
        self.known.get(&content).cloned().unwrap_or_default()
    }

    /// Whether the photo with this content has yet to be read.
    #[must_use]
    pub fn needs(&self, content: ContentHash) -> bool {
        !self.known.contains_key(&content)
    }

    /// Adds the words of some photos, replacing what was known of them.
    pub fn extend(&mut self, read: impl IntoIterator<Item = (ContentHash, Vec<String>)>) {
        self.known.extend(read);
    }

    /// How many photos have been read.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

fn parse_line(line: &str) -> Option<(ContentHash, Vec<String>)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    Some((content, fields.filter(|word| !word.is_empty()).map(str::to_owned).collect()))
}

/// Reads the words written in each photo. Photos that cannot be opened
/// are left out, so a later run tries them again.
///
/// # Errors
///
/// Fails when the work is stopped.
pub fn read_writing(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    reader: &Reader,
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, Vec<String>)>, String> {
    each_photo(photos, (cancel, report), |relative, _| {
        reader.read(&base(root, relative, READING_SIDE)?.to_rgb8()).ok()
    })
    .map_err(|Cancelled| "Stopped reading the text in photos.".to_owned())
}

#[cfg(test)]
mod tests;
