//! Words written in photos, as words to search by.
//!
//! Each photo is read once, at a size big enough for a sign across a
//! street, and the words are remembered by content hash in the cache, so
//! a moved or renamed photo is not read again. Nothing goes into the
//! sidecars: the words are the model's reading, not the user's.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_text::Reader;

use crate::files::replace;
use crate::picture::base;

/// Photos are read at this size: the finder looks at less, but each line
/// it finds is read from the picture at this size.
const READING_SIDE: u32 = 1280;

/// Every photo read so far, with the words written in it, largest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writing {
    known: HashMap<ContentHash, Vec<String>>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("writing.tsv")
}

impl Writing {
    /// One line per photo: its content hash, then a field for each word.
    /// A photo with nothing written in it has no fields.
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        Self { known: text.lines().filter_map(parse_line).collect() }
    }

    /// Writes the words found so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let lines = self.known.iter().map(|(content, words)| {
            std::iter::once(content.to_string()).chain(words.iter().cloned()).collect::<Vec<_>>()
        });
        let text: String = lines.map(|fields| fields.join("\t") + "\n").collect();
        replace(&file(cache), text.as_bytes())
    }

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
    let done = AtomicUsize::new(0);
    let read: Vec<Option<(ContentHash, Vec<String>)>> = photos
        .par_iter()
        .map(|(relative, content)| {
            if cancel.is_requested() {
                return Err("Stopped reading the text in photos.".to_owned());
            }
            let picture = base(root, relative, READING_SIDE);
            let words = picture.and_then(|picture| reader.read(&picture.to_rgb8()).ok());
            report(done.fetch_add(1, Ordering::Relaxed) + 1, photos.len());
            Ok(words.map(|words| (*content, words)))
        })
        .collect::<Result<_, _>>()?;
    Ok(read.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGN: &[u8] = include_bytes!("../../sin-text/tests/fixtures/sign.jpg");

    #[test]
    fn photos_read_are_kept_in_the_cache() {
        let cache = tempfile::tempdir().expect("temp");
        let (sign, blank) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
        let mut writing = Writing::default();
        assert!(writing.is_empty() && writing.needs(sign));
        writing.extend([(sign, vec!["fresh".into(), "bread".into()]), (blank, vec![])]);
        writing.save(cache.path()).expect("saved");
        let loaded = Writing::load(cache.path());
        assert_eq!(loaded, writing);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.words(sign), ["fresh", "bread"]);
        assert!(loaded.words(blank).is_empty() && !loaded.needs(blank));
        assert_eq!(loaded.words(ContentHash::from_bytes([3; 32])), Vec::<String>::new());
        assert!(parse_line("nothex\tbread").is_none(), "a broken line is skipped");
    }

    /// With the real models, when `SIN_TEXT_FINDER` and `SIN_TEXT_READER`
    /// name their files.
    #[test]
    fn photos_are_read_at_a_size_to_read_signs() {
        let Some(finder) = std::env::var_os("SIN_TEXT_FINDER") else { return };
        let Some(model) = std::env::var_os("SIN_TEXT_READER") else { return };
        let (finder, model) = (fs::read(finder).expect("finder"), fs::read(model).expect("reader"));
        let reader = Reader::from_bytes(&finder, &model).expect("loads");
        let root = tempfile::tempdir().expect("root");
        fs::write(root.path().join("a.jpg"), SIGN).expect("photo");
        let content = ContentHash::from_bytes([7; 32]);
        let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), content)];
        let read = read_writing(root.path(), &photos, &reader, &Cancel::default(), &|_, _| {});
        let read = read.expect("read");
        assert_eq!(read.len(), 1, "the missing photo is left for next time");
        assert!(read[0].1.contains(&"bakery".to_owned()), "{read:?}");
        let cancel = Cancel::default();
        cancel.request();
        assert!(read_writing(root.path(), &photos, &reader, &cancel, &|_, _| {}).is_err());
    }
}
