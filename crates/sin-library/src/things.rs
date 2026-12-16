//! What photos show, as words to search by.
//!
//! Each photo is named once, from its thumbnail, and the words are
//! remembered by content hash in the cache, so a moved or renamed photo is
//! not named again. Nothing goes into the sidecars: the words are the
//! model's guesses, not the user's.
//!
//! Words the user took off a photo are kept here too, whichever model
//! gave them, so they stay off.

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

/// Every photo named so far, with its words, surest first, and the words
/// taken off photos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Things {
    known: HashMap<ContentHash, Vec<Seen>>,
    off: HashMap<ContentHash, Vec<String>>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("things.tsv")
}

impl Things {
    /// One line per photo: its content hash, then a `word=percent` field
    /// for each word. A photo the model was unsure of has no fields. A
    /// line for the words taken off a photo starts with `-`, then the
    /// hash, then a field for each word.
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        let (off, known): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with('-'));
        Self {
            known: known.into_iter().filter_map(parse_line).collect(),
            off: off.into_iter().filter_map(parse_off).collect(),
        }
    }

    /// Writes the names found so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let text = self.to_text().map_err(std::io::Error::other)?;
        replace(&file(cache), text.as_bytes())
    }

    fn to_text(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        for (content, seen) in &self.known {
            write!(text, "{content}")?;
            for Seen { word, sure } in seen {
                write!(text, "\t{word}={sure}")?;
            }
            text.push('\n');
        }
        for (content, words) in &self.off {
            writeln!(text, "-{content}\t{}", words.join("\t"))?;
        }
        Ok(text)
    }

    /// The words the photo with this content was named with, if it was named.
    pub fn get(&self, content: ContentHash) -> Option<&[Seen]> {
        self.known.get(&content).map(Vec::as_slice)
    }

    /// The words for a photo, surest first, less those taken off; none if
    /// it was never named.
    #[must_use]
    pub fn words(&self, content: ContentHash) -> Vec<String> {
        self.words_and(content, [])
    }

    /// The words for a photo, then those `also` gives it, each once, less
    /// those taken off.
    pub fn words_and<'a>(
        &self,
        content: ContentHash,
        also: impl IntoIterator<Item = &'a str>,
    ) -> Vec<String> {
        let off = self.off.get(&content).map(Vec::as_slice).unwrap_or_default();
        let mut words: Vec<String> = Vec::new();
        let mut keep = |word: &str| {
            if !off.iter().any(|gone| gone == word) && !words.iter().any(|kept| kept == word) {
                words.push(word.to_owned());
            }
        };
        self.get(content).unwrap_or_default().iter().for_each(|seen| keep(&seen.word));
        also.into_iter().for_each(keep);
        words
    }

    /// Whether the photo with this content has yet to be named.
    #[must_use]
    pub fn needs(&self, content: ContentHash) -> bool {
        !self.known.contains_key(&content)
    }

    /// Adds the words of some photos, replacing what was known of them.
    pub fn extend(&mut self, named: impl IntoIterator<Item = (ContentHash, Vec<Seen>)>) {
        self.known.extend(named);
    }

    /// Takes `word` off a photo a model got wrong, for good. Returns the
    /// words taken off it before, if this one was not among them.
    pub fn forget(&mut self, content: ContentHash, word: &str) -> Option<Vec<String>> {
        let off = self.off.entry(content).or_default();
        let before = off.clone();
        let fresh = !off.iter().any(|gone| gone == word);
        fresh.then(|| {
            off.push(word.to_owned());
            before
        })
    }

    /// Puts back the words taken off a photo as they were, and returns
    /// them as they are.
    pub fn put_off(&mut self, content: ContentHash, off: Vec<String>) -> Vec<String> {
        let now =
            if off.is_empty() { self.off.remove(&content) } else { self.off.insert(content, off) };
        now.unwrap_or_default()
    }

    /// Takes the photos a newer search named, keeping what is known here,
    /// words taken off included. Returns whether the two differed on a
    /// photo both know, or on the words taken off, so this is saved again.
    pub fn take(&mut self, newer: Self) -> bool {
        let mut differed = self.off != newer.off;
        for (content, seen) in newer.known {
            match self.known.get(&content) {
                Some(known) => differed |= *known != seen,
                None => drop(self.known.insert(content, seen)),
            }
        }
        differed
    }

    /// How many photos have been named.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been named.
    #[must_use]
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

fn parse_off(line: &str) -> Option<(ContentHash, Vec<String>)> {
    let mut fields = line.strip_prefix('-')?.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let words: Vec<String> = fields.filter(|word| !word.is_empty()).map(str::to_owned).collect();
    (!words.is_empty()).then_some((content, words))
}

fn parse_seen(field: &str) -> Option<Seen> {
    let (word, sure) = field.rsplit_once('=')?;
    let sure: u8 = sure.parse().ok().filter(|sure| *sure <= 100)?;
    (!word.is_empty()).then(|| Seen { word: word.to_owned(), sure })
}

/// Names what each photo shows, from its thumbnail, made and kept in the
/// cache if it was not there. Photos that cannot be read are left out, so
/// a later run tries them again.
///
/// # Errors
///
/// Fails when the work is stopped.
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
        assert!(things.forget(blank, "sunset").is_some());
        things.save(cache.path()).expect("saved");
        let loaded = Things::load(cache.path());
        assert_eq!(loaded, things);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.words(dog), ["dog", "golden retriever"]);
        assert!(loaded.words_and(blank, ["sunset"]).is_empty() && !loaded.needs(blank));
        assert_eq!(loaded.words(ContentHash::from_bytes([3; 32])), Vec::<String>::new());
    }

    #[test]
    fn a_wrong_word_is_forgotten_and_stays_forgotten() {
        let (dog, cat) = (ContentHash::from_bytes([1; 32]), ContentHash::from_bytes([2; 32]));
        let mut things = Things::default();
        things.extend([(dog, vec![seen("dog", 91), seen("sofa", 40)])]);
        let newer = things.clone();
        let before = things.forget(dog, "sofa").expect("it was not off");
        assert_eq!((before.len(), things.words(dog)), (0, vec!["dog".to_owned()]));
        assert!(things.forget(dog, "sofa").is_none(), "already off");
        assert!(things.needs(cat) && things.forget(cat, "baby").is_some());
        assert!(things.needs(cat), "taking a word off is not naming");
        let mut newer = newer;
        newer.extend([(cat, vec![seen("cat", 90), seen("baby", 50)])]);
        assert!(things.take(newer), "the newer search had the words still on");
        assert_eq!(
            (things.words(dog), things.words(cat)),
            (vec!["dog".to_owned()], vec!["cat".to_owned()])
        );
        assert_eq!(things.put_off(dog, before), ["sofa"]);
        assert_eq!(things.words(dog), ["dog", "sofa"]);
        assert!(!things.clone().take(things.clone()));
    }

    #[test]
    fn words_from_elsewhere_come_after_the_models_once_each_and_can_be_taken_off() {
        let dog = ContentHash::from_bytes([1; 32]);
        let mut things = Things::default();
        things.extend([(dog, vec![seen("dog", 91), seen("snow", 40)])]);
        assert_eq!(things.words_and(dog, ["snow", "people", "snow"]), ["dog", "snow", "people"]);
        drop(things.forget(dog, "people"));
        assert_eq!(things.words_and(dog, ["people", "sunset"]), ["dog", "snow", "sunset"]);
        assert_eq!(things.put_off(dog, Vec::new()), ["people"]);
        assert_eq!(things, {
            let mut fresh = Things::default();
            fresh.extend([(dog, vec![seen("dog", 91), seen("snow", 40)])]);
            fresh
        });
    }

    #[test]
    fn broken_lines_are_skipped() {
        let lines = ["nothex\tdog=1", &format!("{}\tdog=300", ContentHash::from_bytes([1; 32]))];
        assert!(lines.iter().all(|line| parse_line(line).is_none()));
        assert!(parse_seen("=40").is_none() && parse_seen("dog").is_none());
        assert_eq!(parse_seen("a=b=7"), Some(seen("a=b", 7)));
        let blank = ContentHash::from_bytes([1; 32]);
        assert!(parse_off("nothex\tdog").is_none() && parse_off(&format!("-{blank}")).is_none());
        assert_eq!(parse_off(&format!("-{blank}\tsofa")), Some((blank, vec!["sofa".into()])));
    }

    /// With the real model, when `SIN_THINGS_MODEL` names its file.
    #[test]
    fn photos_are_named_from_their_thumbnails() {
        let Some(model) = std::env::var_os("SIN_THINGS_MODEL") else { return };
        let namer = Namer::from_bytes(&fs::read(model).expect("model")).expect("loads");
        let (root, cache) =
            (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
        fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("photo");
        // WHY: the missing photo has its own hash, or the other's cached thumbnail could stand in
        let (content, gone) = (ContentHash::from_bytes([7; 32]), ContentHash::from_bytes([8; 32]));
        let photos = vec![("a.jpg".into(), content), ("gone.jpg".into(), gone)];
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
