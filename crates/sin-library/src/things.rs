//! What photos show, as words to search by.
//!
//! Each photo is named once, from its thumbnail, and the words are
//! remembered by content hash in the cache, so a moved or renamed photo is
//! not named again. Nothing goes into the sidecars: the words are the
//! model's guesses, not the user's.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::DynamicImage;
use rayon::prelude::*;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_things::{Namer, Seen};

use crate::files::replace;
use crate::picture::thumbnail;

/// Every photo named so far, with its words, surest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Things {
    known: HashMap<ContentHash, Vec<Seen>>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("things.tsv")
}

impl Things {
    /// One line per photo: its content hash, then a `word=percent` field
    /// for each word. A photo the model was unsure of has no fields.
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        Self { known: text.lines().filter_map(parse_line).collect() }
    }

    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let mut text = String::new();
        for (content, seen) in &self.known {
            let _ = write!(text, "{content}");
            for Seen { word, sure } in seen {
                let _ = write!(text, "\t{word}={sure}");
            }
            text.push('\n');
        }
        replace(&file(cache), text.as_bytes())
    }

    pub fn get(&self, content: ContentHash) -> Option<&[Seen]> {
        self.known.get(&content).map(Vec::as_slice)
    }

    /// The words for a photo, surest first; none if it was never named.
    pub fn words(&self, content: ContentHash) -> Vec<String> {
        let seen = self.get(content).unwrap_or_default();
        seen.iter().map(|seen| seen.word.clone()).collect()
    }

    pub fn needs(&self, content: ContentHash) -> bool {
        !self.known.contains_key(&content)
    }

    pub fn extend(&mut self, named: impl IntoIterator<Item = (ContentHash, Vec<Seen>)>) {
        self.known.extend(named);
    }

    /// Takes `word` off a photo the model got wrong. Returns its words as
    /// they were, if the word was there.
    pub fn forget(&mut self, content: ContentHash, word: &str) -> Option<Vec<Seen>> {
        let seen = self.known.get_mut(&content)?;
        let before = seen.clone();
        seen.retain(|seen| seen.word != word);
        (seen.len() != before.len()).then_some(before)
    }

    /// Puts back a photo's words as they were.
    pub fn put(&mut self, content: ContentHash, seen: Vec<Seen>) -> Vec<Seen> {
        self.known.insert(content, seen).unwrap_or_default()
    }

    /// Takes the photos a newer search named, keeping what is known here,
    /// words taken off included. Returns whether the two differed on a
    /// photo both know, so this is saved again.
    pub fn take(&mut self, newer: Self) -> bool {
        let mut differed = false;
        for (content, seen) in newer.known {
            match self.known.get(&content) {
                Some(known) => differed |= *known != seen,
                None => drop(self.known.insert(content, seen)),
            }
        }
        differed
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

fn parse_line(line: &str) -> Option<(ContentHash, Vec<Seen>)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let seen = fields.map(parse_seen).collect::<Option<Vec<_>>>()?;
    Some((content, seen))
}

fn parse_seen(field: &str) -> Option<Seen> {
    let (word, sure) = field.rsplit_once('=')?;
    let sure: u8 = sure.parse().ok().filter(|sure| *sure <= 100)?;
    (!word.is_empty()).then(|| Seen { word: word.to_owned(), sure })
}

/// Names what each photo shows, from its thumbnail, made and kept in the
/// cache if it was not there. Photos that cannot be read are left out, so
/// a later run tries them again.
pub fn find_things(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    (namer, cache): (&Namer, Option<&Path>),
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, Vec<Seen>)>, String> {
    let done = AtomicUsize::new(0);
    let found: Vec<Option<(ContentHash, Vec<Seen>)>> = photos
        .par_iter()
        .map(|(relative, content)| {
            if cancel.is_requested() {
                return Err("Stopped naming what photos show.".to_owned());
            }
            let small = thumbnail(root, relative, *content, cache);
            let seen =
                small.and_then(|small| namer.name(&DynamicImage::ImageRgba8(small).to_rgb8()).ok());
            report(done.fetch_add(1, Ordering::Relaxed) + 1, photos.len());
            Ok(seen.map(|seen| (*content, seen)))
        })
        .collect::<Result<_, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRONAUT: &[u8] = include_bytes!("../../sin-faces/tests/fixtures/astronaut.jpg");

    fn seen(word: &str, sure: u8) -> Seen {
        Seen { word: word.into(), sure }
    }

    #[test]
    fn named_photos_are_kept_in_the_cache() {
        let cache = tempfile::tempdir().expect("temp");
        let (dog, blank) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
        let mut things = Things::default();
        assert!(things.is_empty() && things.needs(dog));
        things
            .extend([(dog, vec![seen("dog", 91), seen("golden retriever", 80)]), (blank, vec![])]);
        things.save(cache.path()).expect("saved");
        let loaded = Things::load(cache.path());
        assert_eq!(loaded, things);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.words(dog), ["dog", "golden retriever"]);
        assert!(loaded.words(blank).is_empty() && !loaded.needs(blank));
        assert_eq!(loaded.words(ContentHash::from_bytes([3; 32])), [] as [String; 0]);
    }

    #[test]
    fn a_wrong_word_is_forgotten_and_stays_forgotten() {
        let (dog, cat) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
        let mut things = Things::default();
        things.extend([(dog, vec![seen("dog", 91), seen("sofa", 40)])]);
        let newer = things.clone();
        let before = things.forget(dog, "sofa").expect("it was there");
        assert_eq!((before.len(), things.words(dog)), (2, vec!["dog".to_owned()]));
        assert!(things.forget(dog, "sofa").is_none() && things.forget(cat, "dog").is_none());
        let mut newer = newer;
        newer.extend([(cat, vec![seen("cat", 90)])]);
        assert!(things.take(newer), "the newer search still had the word");
        assert_eq!(
            (things.words(dog), things.words(cat)),
            (vec!["dog".to_owned()], vec!["cat".to_owned()])
        );
        assert_eq!(things.put(dog, before).len(), 1);
        assert_eq!(things.words(dog), ["dog", "sofa"]);
        assert!(!things.clone().take(things.clone()));
    }

    #[test]
    fn broken_lines_are_skipped() {
        let lines = ["nothex\tdog=1", &format!("{}\tdog=300", ContentHash::from_bytes([1; 32]))];
        assert!(lines.iter().all(|line| parse_line(line).is_none()));
        assert!(parse_seen("=40").is_none() && parse_seen("dog").is_none());
        assert_eq!(parse_seen("a=b=7"), Some(seen("a=b", 7)));
    }

    /// With the real model, when `SIN_THINGS_MODEL` names its file.
    #[test]
    fn photos_are_named_from_their_thumbnails() {
        let Some(model) = std::env::var_os("SIN_THINGS_MODEL") else { return };
        let namer = Namer::from_bytes(&fs::read(model).expect("model")).expect("loads");
        let (root, cache) =
            (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
        fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("photo");
        let content = ContentHash::from_bytes([7; 32]);
        let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), content)];
        let found = find_things(
            root.path(),
            &photos,
            (&namer, Some(cache.path())),
            &Cancel::default(),
            &|_, _| {},
        );
        let found = found.expect("named");
        assert_eq!(found.len(), 1, "the missing photo is left for next time");
        assert_eq!(found[0].1[0].word, "space shuttle");
        let cancel = Cancel::default();
        cancel.request();
        assert!(find_things(root.path(), &photos, (&namer, None), &cancel, &|_, _| {}).is_err());
    }
}
