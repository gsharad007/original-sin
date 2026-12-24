//! The single things a search can ask of a photo, each a row of a table: the
//! words that name it, and how a photo answers.

use sin_core::Shot;

use super::Seen;
use super::day::Day;
use super::number::{Compare, Measure, Number};
use crate::albums::Relation;
use crate::entry::Entry;
use crate::meta::{Flag, Label, Tag};
use crate::quality::Quality;
use crate::stacks::{Part, part};

/// What a search calls something: any of these words.
type Words = &'static [&'static str];

/// Whether a photo is something.
type Is = fn(&Entry) -> bool;

/// Whether a photo says a word.
type Says = fn(&Seen<'_>, &str) -> bool;

/// What a photo is or has, by its row in [`STATES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State(usize);

/// What a photo says, by its row in [`TEXTS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Text(usize);

/// The words after `is:`, and whether a photo is that.
const STATES: [(Words, Is); 19] = [
    (&["fav", "favorite", "favourite", "starred"], |entry| entry.meta.favorite),
    (&["pick", "picked"], |entry| entry.meta.flag == Flag::Picked),
    (&["reject", "rejected"], |entry| entry.meta.flag == Flag::Rejected),
    (&["geotagged", "gps", "location", "placed"], |entry| entry.place().is_some()),
    (&["video", "movie"], Entry::is_video),
    (&["photo", "picture"], |entry| !entry.is_video()),
    (&["tagged", "tags"], |entry| !entry.meta.tags.is_empty()),
    (&["captioned", "caption"], |entry| entry.caption().is_some()),
    (&["noted", "note"], |entry| entry.meta.note.is_some()),
    (&["dated", "date"], |entry| entry.days().is_some()),
    (&["roughly", "rough", "approximate"], |entry| entry.roughly().is_some()),
    (&["people", "faces"], |entry| !entry.meta.people.is_empty()),
    (&["blurry", "blurred", "soft"], |entry| entry.quality.is_some_and(Quality::is_blurry)),
    (&["blinking", "blink", "eyes-closed", "closed-eyes"], |entry| {
        entry.quality.is_some_and(Quality::has_closed_eyes)
    }),
    (&["raw"], is_raw),
    (&["edited", "edits"], |entry| !entry.meta.develop.is_untouched()),
    (&["copy", "virtual"], Entry::is_copy),
    (&["landscape", "wide"], |entry| sides(entry).is_some_and(|(width, height)| width > height)),
    (&["portrait", "tall"], |entry| sides(entry).is_some_and(|(width, height)| width < height)),
];

/// The words before a colon that search a kind of text, and whether a
/// photo's has the word after it.
const TEXTS: [(Words, Says); 12] = [
    (&["tag", "keyword"], |seen, word| {
        seen.entry.meta.tags.iter().any(|tag| within(tag.as_str(), word))
    }),
    (&["person", "people", "face"], |seen, word| {
        seen.entry.meta.people.iter().any(|face| within(&face.name, word))
    }),
    (&["camera"], |seen, word| seen.entry.camera().is_some_and(|camera| within(camera, word))),
    (&["lens"], |seen, word| seen.entry.lens().is_some_and(|lens| within(lens, word))),
    (&["type", "ext"], |seen, word| is_type(seen.entry, word)),
    (&["caption", "title"], |seen, word| {
        seen.entry.caption().is_some_and(|caption| within(caption, word))
    }),
    (&["note", "remark"], |seen, word| {
        seen.entry.meta.note.as_ref().is_some_and(|note| within(note, word))
    }),
    (&["thing", "shows"], |seen, word| seen.entry.things.iter().any(|thing| names(thing, word))),
    (&["text", "says", "reads"], |seen, word| {
        seen.entry.writing.iter().any(|read| read.contains(word))
    }),
    (&["in", "folder"], |seen, word| within(&seen.entry.folder().to_string_lossy(), word)),
    (&["album"], |seen, word| {
        seen.albums.albums_of(seen.entry.path()).iter().any(|album| within(album, word))
    }),
    (&["place", "near"], |seen, word| {
        seen.entry.place_name.as_ref().is_some_and(|place| within(&place.label(), word))
    }),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Test {
    /// Has the word anywhere.
    Text(String),
    /// Has the word in one kind of text.
    Says(Text, String),
    /// Has this keyword, or one within it.
    Within(Tag),
    /// Has a relative of those of this name on it; found by who they are
    /// once the library is known.
    Relative(Relation, String),
    /// Has the person of just this name on it.
    Person(String),
    Number(Measure, Compare, Number),
    Label(Label),
    Is(State),
    Taken(Day),
}

impl State {
    pub(super) fn named(value: &str) -> Option<Self> {
        STATES.iter().position(|(words, _)| words.contains(&value)).map(Self)
    }
}

impl Text {
    /// Keywords, which `#` asks of too.
    pub(super) const TAGS: Self = Self(0);
    /// The people on a photo, whom `@` asks of too.
    pub(super) const PEOPLE: Self = Self(1);

    pub(super) fn named(key: &str) -> Option<Self> {
        TEXTS.iter().position(|(words, _)| words.contains(&key)).map(Self)
    }
}

impl Test {
    /// Whose relatives, and which, this asks for.
    pub(super) fn relative(&self) -> Option<(Relation, &str)> {
        let Self::Relative(relation, word) = self else { return None };
        Some((*relation, word))
    }

    /// The word this looks for among the keywords, if it does.
    pub(super) fn tag_word(&self) -> Option<&str> {
        let (Self::Text(word) | Self::Says(Text::TAGS, word)) = self else { return None };
        Some(word)
    }

    pub(super) fn holds(&self, seen: &Seen<'_>) -> bool {
        let entry = seen.entry;
        match self {
            Self::Text(word) => seen.says(word),
            Self::Says(Text(kind), word) => {
                TEXTS.get(*kind).is_some_and(|(_, has)| has(seen, word))
            }
            Self::Relative(..) => false,
            Self::Person(name) => entry.meta.has_person(name),
            Self::Within(tag) => entry.meta.tags.iter().any(|own| own.is_within(tag)),
            Self::Number(measure, compare, bound) => {
                measure.of(entry).is_some_and(|value| compare.holds(value, *bound))
            }
            Self::Label(label) => entry.meta.label == Some(*label),
            Self::Is(State(state)) => STATES.get(*state).is_some_and(|(_, is)| is(entry)),
            Self::Taken(asked) => entry.days().is_some_and(|days| asked.holds(days)),
        }
    }
}

/// The width and height the photo is seen at.
pub(super) fn sides(entry: &Entry) -> Option<(u32, u32)> {
    let shape = entry.facts.shape?;
    let upright = entry.facts.shot.as_deref().is_some_and(|shot: &Shot| shot.turned);
    let turned = entry.meta.rotation.turns() % 2 == 1;
    let (width, height) = (shape.width(), shape.height());
    Some(if upright == turned { (width, height) } else { (height, width) })
}

fn is_raw(entry: &Entry) -> bool {
    part(entry) == Some(Part::Raw)
}

/// Whether the file is of the type a word names: `raw`, or an extension.
fn is_type(entry: &Entry, word: &str) -> bool {
    let word = if word == "jpeg" { "jpg" } else { word };
    let extension = entry.path().extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let extension = if extension == "jpeg" { "jpg" } else { &extension };
    extension == word || (word == "raw" && is_raw(entry))
}

fn within(text: &str, word: &str) -> bool {
    text.to_lowercase().contains(word)
}

/// Whether a thing's name is the word, or has it as one of its words:
/// `retriever` finds a golden retriever, `dog` does not find a hotdog.
fn names(thing: &str, word: &str) -> bool {
    let thing = thing.to_lowercase();
    thing == word || thing.split(' ').any(|part| part == word)
}
