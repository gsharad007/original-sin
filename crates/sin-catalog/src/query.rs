//! The search box: words and `key:value` filters, all of which must match.
//!
//! `beach #sunset @ada rating>=3 label:red is:fav camera:pixel year:2023`
//! `date:2023-05 after:2023-01-01 before:2024-01-01 date:2019..2021`
//! `in:holidays album:best place:paris is:geotagged is:video type:raw`
//! `iso>=1600 aperture<=2.8 mm:50 shutter<1/500 mp>=20 size>10mb lens:sigma`
//! `thing:dog` (what a model on this computer says the photo shows)
//! `text:bakery` (words a model on this computer read in the photo)
//! `is:blurry` and `is:blinking` (as judged on this computer)
//!
//! `-tag:private` leaves out, `"exact phrase"` keeps words together, and
//! `OR` between two of these takes either: `#beach rome OR paris` is the
//! beach in Rome or in Paris. Brackets group: `(#beach rome) OR (#snow alps)`.

mod asked;
mod day;
mod number;
mod parse;
mod tokens;

use std::cell::OnceCell;

use crate::albums::Albums;
use crate::entry::Entry;
use asked::Test;

/// What a photo must be to match.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Rule {
    /// All of these.
    All(Vec<Self>),
    /// At least one of these.
    Any(Vec<Self>),
    /// Not this.
    Not(Box<Self>),
    One(Test),
}

/// What the search box asks for: words and filters, all of which must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    rules: Vec<Rule>,
}

/// A photo being looked at, with the words it is searched by once they are
/// needed.
struct Seen<'a> {
    entry: &'a Entry,
    albums: &'a Albums,
    words: OnceCell<String>,
}

impl Seen<'_> {
    fn says(&self, word: &str) -> bool {
        let words = self.words.get_or_init(|| self.entry.haystack());
        memchr::memmem::find(words.as_bytes(), word.as_bytes()).is_some()
    }
}

impl Rule {
    fn holds(&self, seen: &Seen<'_>) -> bool {
        match self {
            Self::All(rules) => rules.iter().all(|rule| rule.holds(seen)),
            Self::Any(rules) => rules.iter().any(|rule| rule.holds(seen)),
            Self::Not(rule) => !rule.holds(seen),
            Self::One(test) => test.holds(seen),
        }
    }

    /// One of these.
    fn any_of(tests: impl Iterator<Item = Test>) -> Self {
        let mut rules: Vec<Self> = tests.map(Self::One).collect();
        if rules.len() > 1 { Self::Any(rules) } else { rules.pop().unwrap_or(Self::Any(rules)) }
    }

    /// This, or anything but this.
    fn negated(self, negated: bool) -> Self {
        if negated { Self::Not(Box::new(self)) } else { self }
    }

    /// The plain word this asks for, if it is one.
    const fn word(&self) -> Option<&String> {
        match self {
            Self::One(Test::Text(word)) => Some(word),
            _ => None,
        }
    }

    /// The rule with each word also finding the keywords it is another
    /// word for.
    fn widened(self, albums: &Albums) -> Self {
        let each = |rules: Vec<Self>| rules.into_iter().map(|rule| rule.widened(albums)).collect();
        match self {
            Self::All(rules) => Self::All(each(rules)),
            Self::Any(rules) => Self::Any(each(rules)),
            Self::Not(rule) => Self::Not(Box::new(rule.widened(albums))),
            Self::One(test) => meant(test, albums),
        }
    }
}

/// The test, or any of the keywords its word is another word for, or the
/// people it asks for by whose relatives they are.
fn meant(test: Test, albums: &Albums) -> Rule {
    let people = |(relation, word)| albums.relatives_of(relation, word).into_iter();
    let related = test.relative().into_iter().flat_map(people).map(Test::Person);
    let keywords = test.tag_word().into_iter().flat_map(|word| albums.meant_by(word));
    let meant: Vec<Test> = related.chain(keywords.map(Test::Within)).collect();
    Rule::any_of(std::iter::once(test).chain(meant))
}

impl Query {
    /// The query the text asks for; parts it does not know are looked for
    /// as words.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self { rules: parse::rules(text) }
    }

    /// Whether the query asks for nothing, so every photo matches.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The plain words, as a description to look for:
    /// `kids on a beach year:2023 -rome` reads as `kids on a beach`.
    #[must_use]
    pub fn words(&self) -> String {
        let words: Vec<&str> =
            self.rules.iter().filter_map(Rule::word).map(String::as_str).collect();
        words.join(" ")
    }

    /// The query without its plain words: what still filters a search by
    /// description.
    #[must_use]
    pub fn without_words(&self) -> Self {
        let filters = self.rules.iter().filter(|rule| rule.word().is_none());
        Self { rules: filters.cloned().collect() }
    }

    /// The query with each word also finding the keywords the library says
    /// it is another word for.
    #[must_use]
    pub fn widened(self, albums: &Albums) -> Self {
        Self { rules: self.rules.into_iter().map(|rule| rule.widened(albums)).collect() }
    }

    /// Whether the photo matches every part of the query.
    #[must_use]
    pub fn matches(&self, entry: &Entry, albums: &Albums) -> bool {
        let seen = Seen { entry, albums, words: OnceCell::new() };
        self.rules.iter().all(|rule| rule.holds(&seen))
    }
}

#[cfg(test)]
mod tests;
