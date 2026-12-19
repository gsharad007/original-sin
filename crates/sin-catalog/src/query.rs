//! The search box: words and `key:value` filters, all of which must match.
//!
//! `beach #sunset @ada rating>=3 label:red is:fav camera:pixel year:2023`
//! `date:2023-05 after:2023-01-01 before:2024-01-01 in:holidays album:best`
//! `place:paris is:geotagged is:video -tag:private "exact phrase"`
//! `thing:dog` (what a model on this computer says the photo shows)
//! `text:bakery` (words a model on this computer read in the photo)
//! `is:blurry` and `is:blinking` (as judged on this computer)

use crate::albums::Albums;
use crate::entry::Entry;
use crate::meta::{Flag, Label};
use crate::quality::Quality;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compare {
    Less,
    AtMost,
    Exactly,
    AtLeast,
    More,
}

impl Compare {
    const fn holds(self, value: u8, bound: u8) -> bool {
        match self {
            Self::Less => value < bound,
            Self::AtMost => value <= bound,
            Self::Exactly => value == bound,
            Self::AtLeast => value >= bound,
            Self::More => value > bound,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Favorite,
    Picked,
    Rejected,
    Geotagged,
    Video,
    Photo,
    Tagged,
    Captioned,
    Dated,
    People,
    Blurry,
    Blinking,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Test {
    Text(String),
    Tag(String),
    Person(String),
    Thing(String),
    Written(String),
    Camera(String),
    Folder(String),
    Album(String),
    Place(String),
    Rating(Compare, u8),
    Label(Label),
    Is(State),
    DatePrefix(String),
    After(String),
    Before(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    negated: bool,
    test: Test,
}

/// What the search box asks for: words and filters, all of which must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    terms: Vec<Term>,
}

impl Query {
    /// The query the text asks for; parts it does not know are left out.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self { terms: tokens(text).iter().filter_map(|t| term(t)).collect() }
    }

    /// Whether the query asks for nothing, so every photo matches.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// The plain words, as a description to look for:
    /// `kids on a beach year:2023 -rome` reads as `kids on a beach`.
    #[must_use]
    pub fn words(&self) -> String {
        let words = self.terms.iter().filter_map(|term| match &term.test {
            Test::Text(word) if !term.negated => Some(word.as_str()),
            _ => None,
        });
        words.collect::<Vec<_>>().join(" ")
    }

    /// The query without its plain words: what still filters a search by
    /// description.
    #[must_use]
    pub fn without_words(&self) -> Self {
        let plain = |term: &&Term| !term.negated && matches!(term.test, Test::Text(_));
        Self { terms: self.terms.iter().filter(|term| !plain(term)).cloned().collect() }
    }

    /// Whether the photo matches every part of the query.
    #[must_use]
    pub fn matches(&self, entry: &Entry, albums: &Albums) -> bool {
        let hay =
            self.terms.iter().any(|t| matches!(t.test, Test::Text(_))).then(|| entry.haystack());
        self.terms
            .iter()
            .all(|term| term.negated != passes(&term.test, entry, albums, hay.as_deref()))
    }
}

fn tokens(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => found.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    found.push(current);
    found.retain(|token| !token.is_empty());
    found
}

fn term(token: &str) -> Option<Term> {
    let (negated, body) = match token.strip_prefix('-') {
        Some(rest) if !rest.is_empty() => (true, rest),
        _ => (false, token),
    };
    let test = shorthand(body).or_else(|| rating(body)).or_else(|| keyed(body));
    let test = test.unwrap_or_else(|| Test::Text(body.to_lowercase()));
    let empty = matches!(&test, Test::Text(t) if t.is_empty());
    (!empty).then_some(Term { negated, test })
}

fn shorthand(body: &str) -> Option<Test> {
    let lower = body.to_lowercase();
    if let Some(tag) = lower.strip_prefix('#').filter(|t| !t.is_empty()) {
        return Some(Test::Tag(tag.to_owned()));
    }
    lower.strip_prefix('@').filter(|p| !p.is_empty()).map(|p| Test::Person(p.to_owned()))
}

fn rating(body: &str) -> Option<Test> {
    let lower = body.to_lowercase();
    let rest = lower.strip_prefix("rating").or_else(|| lower.strip_prefix("stars"))?;
    let operators = [
        (">=", Compare::AtLeast),
        ("<=", Compare::AtMost),
        (">", Compare::More),
        ("<", Compare::Less),
        ("=", Compare::Exactly),
        (":", Compare::Exactly),
    ];
    let (compare, number) =
        operators.iter().find_map(|(op, compare)| Some((*compare, rest.strip_prefix(op)?)))?;
    Some(Test::Rating(compare, number.trim().parse().ok()?))
}

fn keyed(body: &str) -> Option<Test> {
    let (key, value) = body.split_once(':')?;
    let value = value.trim().to_lowercase();
    if value.is_empty() {
        return None;
    }
    let key = key.to_lowercase();
    match KEYS.iter().find(|(words, _)| words.contains(&key.as_str())) {
        Some((_, test)) => Some(test(value)),
        None => marked(&key, value),
    }
}

/// Words before a colon that search one kind of text, and the test they
/// make of the words after it.
type KeyTest = (&'static [&'static str], fn(String) -> Test);

/// The words before a colon that search a kind of text, and the test each
/// makes of the words after it.
const KEYS: [KeyTest; 8] = [
    (&["tag", "keyword"], Test::Tag),
    (&["person", "people", "face"], Test::Person),
    (&["camera"], Test::Camera),
    (&["thing", "shows"], Test::Thing),
    (&["text", "says", "reads"], Test::Written),
    (&["in", "folder"], Test::Folder),
    (&["album"], Test::Album),
    (&["place", "near"], Test::Place),
];

/// A filter on how the photo is marked or dated.
fn marked(key: &str, value: String) -> Option<Test> {
    match key {
        "label" | "color" => Label::parse(&value).map(Test::Label),
        "is" | "has" => state(&value).map(Test::Is),
        "year" | "date" | "on" => Some(Test::DatePrefix(value)),
        "after" | "from" => Some(Test::After(value)),
        "before" | "until" => Some(Test::Before(value)),
        _ => None,
    }
}

fn state(value: &str) -> Option<State> {
    STATES.iter().find(|(words, _)| words.contains(&value)).map(|(_, state)| *state)
}

/// The words after `is:` and the state each names.
const STATES: [(&[&str], State); 12] = [
    (&["fav", "favorite", "favourite", "starred"], State::Favorite),
    (&["pick", "picked"], State::Picked),
    (&["reject", "rejected"], State::Rejected),
    (&["geotagged", "gps", "location", "placed"], State::Geotagged),
    (&["video", "movie"], State::Video),
    (&["photo", "picture"], State::Photo),
    (&["tagged", "tags"], State::Tagged),
    (&["captioned", "caption"], State::Captioned),
    (&["dated", "date"], State::Dated),
    (&["people", "faces"], State::People),
    (&["blurry", "blurred", "soft"], State::Blurry),
    (&["blinking", "blink", "eyes-closed", "closed-eyes"], State::Blinking),
];

fn passes(test: &Test, entry: &Entry, albums: &Albums, hay: Option<&str>) -> bool {
    let date = || entry.iso_date().unwrap_or_default();
    match test {
        Test::Rating(compare, bound) => compare.holds(entry.meta.rating.stars(), *bound),
        Test::Label(label) => entry.meta.label == Some(*label),
        Test::Is(state) => is(*state, entry),
        Test::DatePrefix(prefix) => !prefix.is_empty() && date().starts_with(prefix.as_str()),
        Test::After(bound) => entry.iso_date().is_some_and(|d| d.as_str() >= bound.as_str()),
        Test::Before(bound) => entry.iso_date().is_some_and(|d| d.as_str() < bound.as_str()),
        words => contains(words, entry, albums, hay),
    }
}

fn contains(test: &Test, entry: &Entry, albums: &Albums, hay: Option<&str>) -> bool {
    match test {
        Test::Text(word) => hay.is_some_and(|h| h.contains(word.as_str())),
        Test::Tag(word) => {
            entry.meta.tags.iter().any(|t| t.as_str().to_lowercase().contains(word.as_str()))
        }
        Test::Person(word) => {
            entry.meta.people.iter().any(|f| f.name.to_lowercase().contains(word.as_str()))
        }
        Test::Camera(word) => entry.camera().is_some_and(|c| c.contains(word.as_str())),
        Test::Thing(word) => entry.things.iter().any(|thing| names(thing, word)),
        Test::Written(word) => entry.writing.iter().any(|read| read.contains(word.as_str())),
        other => located(other, entry, albums),
    }
}

/// Whether a thing's name is the word, or has it as one of its words:
/// `retriever` finds a golden retriever, `dog` does not find a hotdog.
fn names(thing: &str, word: &str) -> bool {
    let thing = thing.to_lowercase();
    thing == word || thing.split(' ').any(|part| part == word)
}

fn located(test: &Test, entry: &Entry, albums: &Albums) -> bool {
    match test {
        Test::Folder(word) => {
            entry.folder().to_string_lossy().to_lowercase().contains(word.as_str())
        }
        Test::Album(word) => {
            albums.albums_of(entry.path()).iter().any(|a| a.to_lowercase().contains(word.as_str()))
        }
        Test::Place(word) => entry
            .place_name
            .as_ref()
            .is_some_and(|p| p.label().to_lowercase().contains(word.as_str())),
        _ => false,
    }
}

fn is(state: State, entry: &Entry) -> bool {
    match state {
        State::Favorite => entry.meta.favorite,
        State::Picked => entry.meta.flag == Flag::Picked,
        State::Rejected => entry.meta.flag == Flag::Rejected,
        State::Blurry => entry.quality.is_some_and(Quality::is_blurry),
        State::Blinking => entry.quality.is_some_and(Quality::has_closed_eyes),
        other => has(other, entry),
    }
}

/// Whether the photo has what the state asks of its details and kind.
fn has(state: State, entry: &Entry) -> bool {
    match state {
        State::Geotagged => entry.place().is_some(),
        State::Video => entry.is_video(),
        State::Photo => !entry.is_video(),
        State::Tagged => !entry.meta.tags.is_empty(),
        State::Captioned => entry.caption().is_some(),
        State::Dated => entry.date().is_some(),
        State::People => !entry.meta.people.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use sin_core::{Camera, ContentHash, Facts, LocalSecond, MediaKind, Place};

    use super::*;

    #[test]
    fn plain_words_are_a_description_and_the_rest_filters() {
        let query = Query::parse("Kids on a \"sandy beach\" year:2023 -rome #holiday");
        assert_eq!(query.words(), "kids on a sandy beach");
        let filters = query.without_words();
        assert_eq!(filters, Query::parse("year:2023 -rome #holiday"));
        assert_eq!(filters.words(), "");
    }
    use crate::entry::PlaceName;
    use crate::meta::{Face, Meta, Rating, Tag};

    fn facts() -> Facts {
        let bare = Facts::bare(
            PathBuf::from("Holidays/Rome/IMG_1.jpg"),
            MediaKind::Photo,
            ContentHash::from_bytes([0; 32]),
        );
        Facts {
            camera: Camera::parse("Pixel 8"),
            local: LocalSecond::parse_exif("2023:05:14 09:00:00"),
            ..bare
        }
    }

    fn entry() -> Entry {
        let meta = Meta {
            rating: Rating::new(4).expect("rating"),
            label: Some(Label::Red),
            favorite: true,
            tags: ["Sunset", "Family/Kids"].iter().filter_map(|t| Tag::parse(t)).collect(),
            people: vec![Face { name: "Ada King".into(), area: None }],
            place: Place::try_new(41.9, 12.5, None),
            ..Meta::default()
        };
        let mut entry = Entry::new(facts(), meta);
        entry.place_name = Some(PlaceName { city: "Rome".into(), country: "Italy".into() });
        entry.things = vec!["dog".into(), "Golden retriever".into()];
        entry.writing = vec!["bakery".into(), "1987".into()];
        entry.quality = Some(crate::Quality { sharpness: 5, faces: 1, eyes_closed: 1 });
        entry
    }

    fn hits(query: &str) -> bool {
        let mut albums = Albums::default();
        albums.add("Best of 2023", [Path::new("Holidays/Rome/IMG_1.jpg")]);
        Query::parse(query).matches(&entry(), &albums)
    }

    const MATCHING: &str = "|rome|img_1|#sun|tag:kids|@ada|person:king|rating>=4|rating>3|stars:4|\
        rating<=4|rating<5|rating=4|label:red|is:fav|is:geotagged|is:photo|is:tagged|is:people|\
        is:dated|camera:pixel|year:2023|date:2023-05-14|after:2023-05-01|before:2023-06-01|\
        in:holidays|album:best|place:italy|\"ada king\" is:fav|-is:video|-#private|thing:dog|\
        thing:retriever|shows:\"golden retriever\"|retriever|text:bakery|says:bake|reads:1987|bakery|\
        is:blurry|is:blinking|is:eyes-closed";

    const MISSING: &str = "paris|#beach|@bob|rating>4|rating<4|label:blue|is:pick|is:reject|\
        is:video|is:captioned|camera:canon|year:2022|after:2023-06-01|before:2023-05-01|in:work|\
        album:worst|place:spain|-rome|-is:fav|foo:bar|thing:cat|thing:do|-thing:dog|\
        text:bread|-text:bakery|-is:blurry|-is:blink";

    #[test]
    fn every_filter_finds_the_photo_it_describes() {
        for query in MATCHING.split('|') {
            assert!(hits(query), "{query} should match");
        }
    }

    #[test]
    fn every_filter_rejects_a_photo_it_does_not_describe() {
        for query in MISSING.split('|') {
            assert!(!hits(query), "{query} should not match");
        }
    }

    #[test]
    fn unknown_keys_and_values_fall_back_to_plain_words() {
        assert_eq!(Query::parse("label:mauve"), Query::parse("label:mauve"));
        assert!(!hits("label:mauve"));
        assert!(!hits("is:sleepy"));
        assert!(!hits("rating>=x"));
        assert!(Query::parse("  ").is_empty());
        assert!(Query::parse("- # @ tag:").terms.iter().all(|t| matches!(t.test, Test::Text(_))));
    }

    #[test]
    fn quotes_keep_phrases_together() {
        assert_eq!(tokens("a \"b c\" d"), ["a", "b c", "d"]);
        assert_eq!(tokens("tag:\"new york\""), ["tag:new york"]);
    }

    #[test]
    fn an_entry_without_a_date_fails_date_filters() {
        let mut entry = entry();
        entry.facts.local = None;
        let albums = Albums::default();
        for query in ["date:2023", "after:2000-01-01", "before:2100-01-01", "is:dated"] {
            assert!(!Query::parse(query).matches(&entry, &albums), "{query}");
        }
    }
}
