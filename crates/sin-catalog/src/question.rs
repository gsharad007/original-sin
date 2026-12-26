//! Questions in plain words, read as a search: `photos of Ana at the beach
//! last summer`, `how many videos in 2020`, `who was in Rome with Bo`.
//!
//! Nothing is guessed: each part is a word this knows, or a name or place
//! of the library. Filters such as `is:fav` keep their meaning, and what is
//! left over is searched for as it stands.

mod answer;
mod holidays;
mod people;
mod periods;
mod places;
mod recurring;
#[cfg(test)]
mod tests;
mod words;

use time::Date;

use crate::albums::Albums;
use crate::catalog::Overview;

/// What a question is after.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wants {
    /// The photos.
    #[default]
    Photos,
    /// How many there are.
    Count,
    /// The first and the last day.
    When,
    /// The towns.
    Where,
    /// The people.
    Who,
}

/// A question as understood.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Question {
    /// The search that finds the photos.
    pub search: String,
    /// What it is after.
    pub wants: Wants,
    /// Whether the text surely asks in plain words, rather than being
    /// words to look for.
    pub sure: bool,
    /// Whose birthday it turns on that is not known.
    pub unborn: Option<String>,
}

/// What the library knows that a question may name.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    /// The day it is, for `last summer`.
    pub today: Date,
    /// The people, places and albums there are.
    pub overview: &'a Overview,
    /// When people were born, and whose relatives they are.
    pub albums: &'a Albums,
    /// Whether words that name nothing are to describe the photos, so stay
    /// as they stand.
    pub describing: bool,
}

/// The next words read as one thing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Phrase {
    /// How many words it takes.
    count: usize,
    /// What it asks for, as a search says it.
    search: String,
    /// Whether someone who types this surely asks in plain words.
    sure: bool,
    /// Whose birthday would be needed.
    unborn: Option<String>,
}

impl Phrase {
    fn new(count: usize, search: impl Into<String>) -> Self {
        Self { count, search: search.into(), ..Self::default() }
    }

    /// The phrase, after this many words that lead to it.
    fn after(self, words: usize) -> Self {
        Self { count: self.count + words, ..self }
    }

    fn sure(self) -> Self {
        Self { sure: true, ..self }
    }
}

/// The question a text asks; none if it is empty.
#[must_use]
pub fn read(text: &str, known: &Known<'_>) -> Option<Question> {
    let words = words::parted(text);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (opened, wants) = words::opening(&words);
    let mut reader = Reader::new(known, opened > 0);
    reader.all(words.get(opened..)?);
    let search = reader.found.join(" ").trim_end_matches(" OR").to_owned();
    let question = Question { search, wants, sure: reader.sure, unborn: reader.unborn };
    (!words.is_empty()).then_some(question)
}

/// Reads a question a phrase at a time.
struct Reader<'a> {
    known: &'a Known<'a>,
    found: Vec<String>,
    /// Whether what comes next is left out: `without`.
    negated: bool,
    /// Whether the text surely asks in plain words.
    sure: bool,
    unborn: Option<String>,
}

impl<'a> Reader<'a> {
    const fn new(known: &'a Known<'a>, sure: bool) -> Self {
        Self { known, found: Vec::new(), negated: false, sure, unborn: None }
    }

    fn all(&mut self, mut words: &[&str]) {
        while !words.is_empty() {
            let phrase = self.next(words);
            words = words.get(phrase.count.max(1)..).unwrap_or_default();
            self.take(phrase);
        }
    }

    fn next(&mut self, words: &[&str]) -> Phrase {
        let known = self.known;
        let time = periods::phrase(words, known.today).or_else(|| recurring::phrase(words));
        time.or_else(|| people::phrase(words, known))
            .or_else(|| places::phrase(words, known.overview))
            .unwrap_or_else(|| self.alone(words))
    }

    /// A word that names nothing the library knows.
    fn alone(&mut self, words: &[&str]) -> Phrase {
        let word = words.first().copied().unwrap_or_default();
        self.negated |= words::NEGATING.contains(&word);
        Phrase::new(1, words::alone(word, self.known.describing))
    }

    fn take(&mut self, phrase: Phrase) {
        self.sure |= phrase.sure;
        self.unborn = self.unborn.take().or(phrase.unborn);
        if phrase.search.is_empty() {
            return;
        }
        let negated = std::mem::take(&mut self.negated);
        self.found.push(if negated { left_out(&phrase.search) } else { phrase.search });
    }
}

/// The search for anything but this.
fn left_out(search: &str) -> String {
    let mut unquoted = search.split('"').step_by(2);
    let one = search.starts_with('(') || unquoted.all(|text| !text.contains(' '));
    if one { format!("-{search}") } else { format!("-({search})") }
}

/// A name as a search takes it, in quotes if it is of several words.
fn quoted(key: &str, name: &str) -> String {
    if name.contains(char::is_whitespace) {
        format!("{key}\"{name}\"")
    } else {
        format!("{key}{name}")
    }
}

/// The words of the longest name that the words start with, and that name.
fn longest<'n>(
    words: &[&str],
    names: impl Iterator<Item = &'n String>,
) -> Option<(usize, &'n String)> {
    let starts = |name: &'n String| {
        let lower = name.to_lowercase();
        let parts: Vec<&str> = lower.split_whitespace().collect();
        (!parts.is_empty() && words.starts_with(&parts)).then_some((parts.len(), name))
    };
    names.filter_map(starts).max_by_key(|(count, _)| *count)
}
