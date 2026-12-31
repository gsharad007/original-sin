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
use std::path::{Path, PathBuf};

use image::DynamicImage;
use sin_catalog::Held;
use sin_core::ContentHash;
use sin_engine::{Cancel, Cancelled};
use sin_things::{Namer, Seen};

use sin_imaging::kept::Kept;
use sin_imaging::kept::each_photo;
use sin_imaging::picture::thumbnail;

/// Every photo named so far, with its words, surest first, and the words
/// taken off photos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Things {
    known: Held<HashMap<ContentHash, Held<Vec<Seen>>>>,
    off: Held<HashMap<ContentHash, Vec<String>>>,
}

/// One line per photo: its content hash, then a `word=percent` field for
/// each word. A photo the model was unsure of has no fields. A line for the
/// words taken off a photo starts with `-`, then the hash, then a field for
/// each word.
impl Kept for Things {
    const FILE: &'static str = "things.tsv";

    fn read(text: &str) -> Self {
        let (off, known): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with('-'));
        Self {
            known: known.into_iter().filter_map(parse_line).collect::<HashMap<_, _>>().into(),
            off: off.into_iter().filter_map(parse_off).collect::<HashMap<_, _>>().into(),
        }
    }

    fn text(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        for (content, seen) in self.known.iter() {
            write!(text, "{content}")?;
            for Seen { word, sure } in seen.iter() {
                write!(text, "\t{word}={sure}")?;
            }
            text.push('\n');
        }
        for (content, words) in self.off.iter() {
            writeln!(text, "-{content}\t{}", words.join("\t"))?;
        }
        Ok(text)
    }
}

impl Things {
    /// The words the photo with this content was named with, if it was named.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<&[Seen]> {
        self.known.get(&content).map(|seen| seen.as_slice())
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
        self.known.extend(named.into_iter().map(|(photo, seen)| (photo, seen.into())));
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
    pub fn take(&mut self, newer: &Self) -> bool {
        let known = |content: &ContentHash| self.known.get(content);
        let differs = |(content, seen)| known(content).is_some_and(|known| known != seen);
        let differed = self.off != newer.off || newer.known.iter().any(differs);
        let fresh = newer.known.iter().filter(|(content, _)| known(content).is_none());
        let fresh: Vec<_> = fresh.map(|(content, seen)| (*content, seen.clone())).collect();
        if !fresh.is_empty() {
            self.known.extend(fresh);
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

fn parse_line(line: &str) -> Option<(ContentHash, Held<Vec<Seen>>)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let seen = fields.map(parse_seen).collect::<Option<Vec<_>>>()?;
    Some((content, seen.into()))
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
    each_photo(photos, (cancel, report), |relative, content| {
        let small = thumbnail(root, relative, content, cache)?;
        namer.name(&DynamicImage::ImageRgba8(small).to_rgb8()).ok()
    })
    .map_err(|Cancelled| "Stopped naming what photos show.".to_owned())
}

#[cfg(test)]
mod tests;
