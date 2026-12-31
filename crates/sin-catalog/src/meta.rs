use std::collections::BTreeSet;
use std::fmt;

use sin_core::{Extras, Place, Said};

use crate::develop::{Adjust, Develop};
use crate::when::When;
use sin_cast::SaturatingFrom;

/// Stars, from none to five.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rating(u8);

impl Rating {
    /// The most stars a photo can have.
    pub const MAX: u8 = 5;

    /// The rating of this many stars; none above five.
    #[must_use]
    pub const fn new(stars: u8) -> Option<Self> {
        if stars <= Self::MAX { Some(Self(stars)) } else { None }
    }

    /// How many stars.
    #[must_use]
    pub const fn stars(self) -> u8 {
        self.0
    }
}

/// A colour label, as Lightroom and Bridge give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Label {
    /// Red.
    Red,
    /// Yellow.
    Yellow,
    /// Green.
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
}

impl Label {
    /// Every label, in the order a menu shows them.
    pub const ALL: [Self; 5] = [Self::Red, Self::Yellow, Self::Green, Self::Blue, Self::Purple];

    /// The label's name, as menus and XMP write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }

    /// The label with this name, in any case; none if the text names none.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|label| label.name().eq_ignore_ascii_case(text.trim()))
    }
}

/// Whether a photo is marked to keep or to throw away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Flag {
    /// Not marked.
    #[default]
    Unflagged,
    /// Marked to keep.
    Picked,
    /// Marked to throw away.
    Rejected,
}

/// Quarter turns clockwise, applied on top of the camera's own orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rotation(u8);

impl Rotation {
    /// This many quarter turns, past a whole turn counted again from none.
    #[must_use]
    pub const fn quarter_turns(turns: u8) -> Self {
        Self(turns % 4)
    }

    /// How many quarter turns, from 0 to 3.
    #[must_use]
    pub const fn turns(self) -> u8 {
        self.0
    }

    /// How many degrees clockwise.
    #[must_use]
    pub fn degrees(self) -> u16 {
        u16::from(self.0) * 90
    }

    /// The turn of this many degrees clockwise; none unless it is a whole
    /// number of quarter turns.
    #[must_use]
    pub fn from_degrees(degrees: i64) -> Option<Self> {
        let turns = u8::try_from(degrees.rem_euclid(360) / 90).ok()?;
        (degrees % 90 == 0).then_some(Self(turns))
    }

    /// This turn, then `other`.
    #[must_use]
    pub const fn then(self, other: Self) -> Self {
        Self::quarter_turns(self.0 + other.0)
    }

    /// Where a point on the photo, in fractions of its width and height,
    /// lands once the photo is turned.
    #[must_use]
    pub fn turn_point(self, (x, y): (f64, f64)) -> (f64, f64) {
        match self.0 {
            1 => (1.0 - y, x),
            2 => (1.0 - x, 1.0 - y),
            3 => (y, 1.0 - x),
            _ => (x, y),
        }
    }

    /// Where a point on the turned photo was before the turn.
    #[must_use]
    pub fn unturn_point(self, (u, v): (f64, f64)) -> (f64, f64) {
        Self::quarter_turns(4 - self.0).turn_point((u, v))
    }
}

/// A keyword, possibly nested: `Places/France/Paris`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(String);

impl Tag {
    /// The keyword the text names, its parts split at `/` or `|` and trimmed;
    /// none if it has no parts.
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> =
            text.split(['/', '|']).map(str::trim).filter(|part| !part.is_empty()).collect();
        (!parts.is_empty()).then(|| Self(parts.join("/")))
    }

    /// The keyword with its parts joined by `/`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The last part: `Paris` of `Places/France/Paris`.
    #[must_use]
    pub fn leaf(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// Each part, outermost first.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// How many parts the keyword has.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.segments().count()
    }

    /// The keyword with its parts joined by `separator`.
    #[must_use]
    pub fn joined(&self, separator: char) -> String {
        self.0.replace('/', &separator.to_string())
    }

    /// Whether this keyword is `other` or nested in it.
    #[must_use]
    pub fn is_within(&self, other: &Self) -> bool {
        self == other
            || self.0.strip_prefix(other.as_str()).is_some_and(|rest| rest.starts_with('/'))
    }

    /// This keyword with `from`, which it is or is nested in, called `to`;
    /// none if it is neither.
    #[must_use]
    pub fn renamed(&self, from: &Self, to: &Self) -> Option<Self> {
        let rest = self.0.strip_prefix(from.as_str()).filter(|_| self.is_within(from))?;
        Some(Self(format!("{to}{rest}")))
    }

    /// The keyword's name, and each it is nested in: `Places/France` and
    /// `Places`.
    pub(crate) fn and_outer(&self) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(self.as_str()), |name| Some(name.rsplit_once('/')?.0))
    }

    /// The keyword this one is nested in, if any.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        self.0.rsplit_once('/').map(|(parent, _)| Self(parent.to_owned()))
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A rectangle in ten-thousandths of the picture, measured from its centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Area {
    /// The centre's distance from the left edge.
    pub x: u16,
    /// The centre's distance from the top edge.
    pub y: u16,
    /// The width.
    pub w: u16,
    /// The height.
    pub h: u16,
}

impl Area {
    /// How many parts the picture's width and height are measured in.
    pub const SCALE: f64 = 10_000.0;

    /// The area of these fractions of the picture; none if any is not between
    /// 0 and 1.
    #[must_use]
    pub fn from_fractions(x: f64, y: f64, w: f64, h: f64) -> Option<Self> {
        Some(Self { x: scaled(x)?, y: scaled(y)?, w: scaled(w)?, h: scaled(h)? })
    }

    /// The centre across and down, the width and the height, as fractions of
    /// the picture.
    #[must_use]
    pub fn fractions(self) -> [f64; 4] {
        [self.x, self.y, self.w, self.h].map(|v| f64::from(v) / Self::SCALE)
    }
}

fn scaled(value: f64) -> Option<u16> {
    (value.is_finite() && (0.0..=1.0).contains(&value))
        .then(|| u16::saturating_from((value * Area::SCALE).round()))
}

/// A person named on a photo.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Face {
    /// Their name.
    pub name: String,
    /// Where their face is, if marked.
    pub area: Option<Area>,
}

/// What the user keeps about one photo, written to its XMP sidecar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// Its stars.
    pub rating: Rating,
    /// Whether it is marked to keep or throw away.
    pub flag: Flag,
    /// Its colour label.
    pub label: Option<Label>,
    /// Whether it is a favourite.
    pub favorite: bool,
    /// Its keywords.
    pub tags: BTreeSet<Tag>,
    /// Its caption.
    pub caption: Option<String>,
    /// Where it was taken, set by the user or the location history.
    pub place: Option<Place>,
    /// How it is turned.
    pub rotation: Rotation,
    /// The people named on it.
    pub people: Vec<Face>,
    /// When the photo was taken, set by the user to fix a wrong camera clock.
    pub taken: Option<When>,
    /// Edits shown and exported but never written into the file.
    pub develop: Develop,
    /// Who made the photo, as `dc:creator`.
    pub creator: Option<String>,
    /// The copyright notice, as `dc:rights`.
    pub copyright: Option<String>,
    /// What is remarked of the photo between those who work on it, which
    /// copies do not carry, as `photoshop:Instructions`.
    pub note: Option<String>,
}

impl Meta {
    /// Whether nothing is kept about the photo.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Two records of one photo changed apart, as on two computers at
    /// once: this newer one's stars, caption, edits and the rest, with the
    /// tags and people of both.
    #[must_use]
    pub fn merged(mut self, older: &Self) -> Self {
        self.tags.extend(older.tags.iter().cloned());
        let more: Vec<Face> =
            older.people.iter().filter(|face| !self.has_person(&face.name)).cloned().collect();
        self.people.extend(more);
        self
    }

    /// This with what is said of a copy of the photo: the most stars, the
    /// tags and people of both, and what was not said here.
    #[must_use]
    pub fn richer_by(&self, copy: &Self) -> Self {
        Self {
            rating: self.rating.max(copy.rating),
            favorite: self.favorite || copy.favorite,
            label: self.label.or(copy.label),
            place: self.place.or(copy.place),
            taken: self.taken.or(copy.taken),
            ..self.with_words_of(copy)
        }
    }

    /// This with the tags, people and words of both, where both have words
    /// this one's.
    fn with_words_of(&self, copy: &Self) -> Self {
        Self {
            caption: either(self.caption.as_ref(), copy.caption.as_ref()),
            creator: either(self.creator.as_ref(), copy.creator.as_ref()),
            copyright: either(self.copyright.as_ref(), copy.copyright.as_ref()),
            note: either(self.note.as_ref(), copy.note.as_ref()),
            ..self.clone().merged(copy)
        }
    }

    /// Takes in what a Takeout says of the photo: a favourite becomes one,
    /// people not yet named are, and it gets the date, place or caption it
    /// has none of. Nothing is taken off. One in Google's bin is rejected,
    /// unless it was picked.
    pub fn gain(&mut self, extras: &Extras) {
        self.favorite |= extras.favorite;
        if extras.is_trashed && self.flag == Flag::Unflagged {
            self.flag = Flag::Rejected;
        }
        let new = extras.people.iter().filter(|name| !self.has_person(name));
        let new: Vec<Face> = new.map(|name| Face { name: name.clone(), area: None }).collect();
        self.people.extend(new);
        self.taken = self.taken.take().or_else(|| extras.taken.map(When::At));
        self.place = self.place.or(extras.place);
        self.caption = self.caption.take().or_else(|| extras.caption.clone());
    }

    /// The names of the people on it.
    #[must_use]
    pub fn names(&self) -> BTreeSet<&str> {
        self.people.iter().map(|face| face.name.as_str()).collect()
    }

    /// Whether the person of this name, in any case, is on it.
    #[must_use]
    pub fn has_person(&self, name: &str) -> bool {
        self.people.iter().any(|face| face.name.eq_ignore_ascii_case(name))
    }

    /// What a photo with no sidecar starts with: what the file says.
    pub fn told(said: &Said) -> Self {
        let area = |[x, y, w, h]: [u16; 4]| Area { x, y, w, h };
        Self {
            rating: Rating::new(said.stars.min(Rating::MAX)).unwrap_or_default(),
            flag: if said.rejected { Flag::Rejected } else { Flag::Unflagged },
            label: said.label.as_deref().and_then(Label::parse),
            tags: said.tags.iter().filter_map(|tag| Tag::parse(tag)).collect(),
            caption: tidy(said.caption.as_deref()),
            people: said
                .people
                .iter()
                .map(|person| Face { name: person.name.clone(), area: person.area.map(area) })
                .collect(),
            creator: tidy(said.creator.as_deref()),
            copyright: tidy(said.copyright.as_deref()),
            develop: crate::develop::lightroom::recipe(&said.edits).unwrap_or_default(),
            ..Self::default()
        }
    }
}

/// One change the user makes to one or many photos at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Gives these stars.
    Rate(Rating),
    /// Marks the photo to keep or throw away.
    Flag(Flag),
    /// Gives this colour label, or takes it off.
    Label(Option<Label>),
    /// Marks the photo a favourite, or not.
    Favorite(bool),
    /// Adds this keyword.
    AddTag(Tag),
    /// Takes off this keyword and those nested in it.
    RemoveTag(Tag),
    /// Sets the caption, trimmed, or takes it off. A catalog fills in the
    /// photo's own details where it says `{place}` and the like.
    Caption(Option<String>),
    /// Sets where the photo was taken, or takes it off.
    Place(Option<Place>),
    /// Turns the photo further.
    Rotate(Rotation),
    /// Names a person on the photo, unless they are already named there.
    AddPerson(Face),
    /// Takes off every face named this, in any case.
    RemovePerson(String),
    /// Sets when the photo was taken, or goes back to the camera's time.
    Taken(Option<When>),
    /// Changes the edits.
    Develop(Adjust),
    /// Sets who made the photo, trimmed, or takes it off.
    Creator(Option<String>),
    /// Sets the copyright notice, trimmed, or takes it off.
    Copyright(Option<String>),
    /// Sets the note, trimmed, or takes it off.
    Note(Option<String>),
}

impl Edit {
    /// Whether the edit goes to the files stacked with a photo too: what
    /// is said of it and how it is turned do; how its picture is drawn,
    /// and faces marked on it, do not.
    #[must_use]
    pub const fn shared_in_stacks(&self) -> bool {
        !matches!(self, Self::Develop(_) | Self::AddPerson(_) | Self::RemovePerson(_))
    }

    /// Makes the change to `meta`.
    pub fn apply(&self, meta: &mut Meta) {
        match self {
            Self::Rate(rating) => meta.rating = *rating,
            Self::Flag(flag) => meta.flag = *flag,
            Self::Label(label) => meta.label = *label,
            Self::Favorite(favorite) => meta.favorite = *favorite,
            Self::Place(place) => meta.place = *place,
            Self::Rotate(turn) => meta.rotation = meta.rotation.then(*turn),
            Self::Taken(taken) => meta.taken = *taken,
            Self::Develop(adjust) => adjust.apply(&mut meta.develop),
            words => words.apply_words(meta),
        }
    }

    /// The tags, caption, people, creator, copyright and note.
    fn apply_words(&self, meta: &mut Meta) {
        match self {
            Self::AddTag(tag) => drop(meta.tags.insert(tag.clone())),
            Self::RemoveTag(tag) => meta.tags.retain(|kept| !kept.is_within(tag)),
            Self::Caption(caption) => meta.caption = tidy(caption.as_deref()),
            Self::AddPerson(face) => add_person(meta, face),
            Self::RemovePerson(name) => meta.people.retain(|f| !f.name.eq_ignore_ascii_case(name)),
            Self::Creator(creator) => meta.creator = tidy(creator.as_deref()),
            Self::Copyright(copyright) => meta.copyright = tidy(copyright.as_deref()),
            Self::Note(note) => meta.note = tidy(note.as_deref()),
            _ => {}
        }
    }

    /// A copy of `meta` with the change made.
    #[must_use]
    pub fn applied(&self, meta: &Meta) -> Meta {
        let mut changed = meta.clone();
        self.apply(&mut changed);
        changed
    }
}

/// The first of two texts, or the second if there is none.
fn either(mine: Option<&String>, other: Option<&String>) -> Option<String> {
    mine.or(other).cloned()
}

fn add_person(meta: &mut Meta, face: &Face) {
    let name = face.name.trim();
    let same = |known: &Face| face.area.is_none() || known.area == face.area;
    let known = meta.people.iter().any(|known| known.name == name && same(known));
    if !name.is_empty() && !known {
        meta.people.push(Face { name: name.to_owned(), area: face.area });
    }
}

pub(crate) fn tidy(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests;
