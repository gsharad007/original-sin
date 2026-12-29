//! What a Takeout says of one photo besides the photo itself.

use std::collections::BTreeSet;

use crate::moment::LocalSecond;
use crate::place::Place;

/// What is said of one photo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Whether it is a favourite.
    pub favorite: bool,
    /// The names of the people on it.
    pub people: BTreeSet<String>,
    /// The names of the albums it is in.
    pub albums: BTreeSet<String>,
    /// When it was taken, by its own clock.
    pub taken: Option<LocalSecond>,
    /// Where it was taken.
    pub place: Option<Place>,
    /// Its caption.
    pub caption: Option<String>,
    /// Whether someone put it in the bin where this comes from.
    pub is_trashed: bool,
}

impl Extras {
    /// Says this of a photo.
    #[must_use]
    pub fn new<'a>(
        favorite: bool,
        people: impl IntoIterator<Item = &'a str>,
        albums: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let owned = |name: &str| name.to_owned();
        Self {
            favorite,
            people: people.into_iter().map(owned).collect(),
            albums: albums.into_iter().map(owned).collect(),
            ..Self::default()
        }
    }

    /// Whether nothing is said.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether it says when or where the photo was taken, or its caption.
    #[must_use]
    pub const fn has_details(&self) -> bool {
        self.taken.is_some() || self.place.is_some() || self.caption.is_some()
    }

    /// Takes in what else is said of the photo.
    pub fn join(&mut self, other: Self) {
        self.favorite |= other.favorite;
        self.is_trashed |= other.is_trashed;
        self.people.extend(other.people);
        self.albums.extend(other.albums);
        self.taken = self.taken.or(other.taken);
        self.place = self.place.or(other.place);
        self.caption = self.caption.take().or(other.caption);
    }

    /// What this says that `known` does not; people are the same in any case.
    #[must_use]
    pub fn beyond(&self, known: &Self) -> Self {
        let is_known = |name: &str| known.people.iter().any(|k| k.eq_ignore_ascii_case(name));
        Self {
            favorite: self.favorite && !known.favorite,
            people: self.people.iter().filter(|name| !is_known(name)).cloned().collect(),
            albums: self.albums.difference(&known.albums).cloned().collect(),
            taken: self.taken.filter(|_| known.taken.is_none()),
            place: self.place.filter(|_| known.place.is_none()),
            caption: self.caption.clone().filter(|_| known.caption.is_none()),
            is_trashed: self.is_trashed && !known.is_trashed,
        }
    }
}
