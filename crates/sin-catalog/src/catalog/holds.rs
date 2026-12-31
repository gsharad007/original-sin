//! Which photos a collection and a search take in.

use std::collections::HashSet;

use super::{Catalog, Collection, Sort, SortKey};
use crate::albums::Albums;
use crate::entry::Entry;
use crate::held::Held;
use crate::meta::{Flag, Meta};
use crate::quality::Quality;
use crate::query::Query;
use crate::when::month_of;

/// How many photos are looked at one by one to tell whether a change to them
/// moved any; with more, choosing them all again is as quick.
const FEW: usize = 512;

/// What a collection and a search take in.
pub(super) struct Taken<'a> {
    collection: &'a Collection,
    members: HashSet<usize>,
    /// The saved search the collection is, if it is one.
    saved: Option<Query>,
    query: Query,
    albums: &'a Albums,
}

impl Taken<'_> {
    pub(super) fn holds(&self, at: usize, entry: &Entry) -> bool {
        Catalog::belongs((at, entry), self.collection, &self.members)
            && self.saved.as_ref().is_none_or(|saved| saved.matches(entry, self.albums))
            && self.query.matches(entry, self.albums)
    }

    /// Whether the photo is taken in as it was when `was` was said of it, and
    /// has kept its place among the others.
    fn stays(&self, (at, now): (usize, &Entry), was: &Held<Meta>, by_stars: bool) -> bool {
        let moved = (was.taken, was.place) != (now.meta.taken, now.meta.place)
            || (by_stars && was.rating != now.meta.rating);
        let was = Entry { meta: was.clone(), ..now.clone() };
        !moved && self.holds(at, &was) == self.holds(at, now)
    }
}

impl Catalog {
    pub(super) fn taken<'a>(&'a self, collection: &'a Collection, query: &Query) -> Taken<'a> {
        let saved = match collection {
            Collection::Search(name) => {
                self.albums.search(name).map(|words| Query::parse(words).widened(&self.albums))
            }
            _ => None,
        };
        let query = query.clone().widened(&self.albums);
        let members = self.members(collection);
        Taken { collection, members, saved, query, albums: &self.albums }
    }

    /// Whether [`Self::select`] surely gives what it gave before these
    /// photos changed from what was said of them, so that a star given does
    /// not go through the whole library.
    #[must_use]
    pub fn stays(
        &self,
        (collection, query, sort): (&Collection, &Query, Sort),
        before: &[(usize, Held<Meta>)],
    ) -> bool {
        if before.get(FEW).is_some() || self.groups(collection).is_some() {
            return false;
        }
        let taken = self.taken(collection, query);
        let by_stars = sort.key == SortKey::Rating;
        before.iter().all(|(at, was)| {
            self.get(*at).is_some_and(|now| taken.stays((*at, now), was, by_stars))
        })
    }

    fn belongs(
        (at, entry): (usize, &Entry),
        collection: &Collection,
        members: &HashSet<usize>,
    ) -> bool {
        match collection {
            Collection::Trashed => entry.is_trashed(),
            Collection::Paths(_) => members.contains(&at),
            _ if entry.is_trashed() => false,
            Collection::All | Collection::Search(_) => true,
            Collection::Folder(folder) => entry.folder().starts_with(folder),
            Collection::Album(_) | Collection::Duplicates | Collection::Bursts => {
                members.contains(&at)
            }
            Collection::Blurry => entry.quality.is_some_and(Quality::is_blurry),
            Collection::ClosedEyes => entry.quality.is_some_and(Quality::has_closed_eyes),
            other => Self::belongs_by_date(entry, other)
                .unwrap_or_else(|| Self::belongs_by_meta(entry, other)),
        }
    }

    fn belongs_by_date(entry: &Entry, collection: &Collection) -> Option<bool> {
        let days = entry.days();
        let date = days.filter(|(from, to)| from == to).map(|(day, _)| day);
        Some(match collection {
            Collection::Year(year) => {
                days.is_some_and(|(from, to)| from.year() == *year && to.year() == *year)
            }
            Collection::Month(year, month) => days.and_then(month_of) == Some((*year, *month)),
            Collection::Roughly(when) => entry.meta.taken == Some(*when),
            Collection::Undated => days.is_none(),
            Collection::OnThisDay(month, day) => {
                date.is_some_and(|d| u8::from(d.month()) == *month && d.day() == *day)
            }
            Collection::Event(first, last) => {
                entry.taken().is_some_and(|at| (*first..=*last).contains(&at))
            }
            other => return Self::belongs_by_judgement(entry, other),
        })
    }

    /// Whether the photo is a favourite, picked or rejected as the
    /// collection asks; none for other collections.
    fn belongs_by_judgement(entry: &Entry, collection: &Collection) -> Option<bool> {
        Some(match collection {
            Collection::Favorites => entry.meta.favorite,
            Collection::Picked => entry.meta.flag == Flag::Picked,
            Collection::Rejected => entry.meta.flag == Flag::Rejected,
            _ => return None,
        })
    }

    fn belongs_by_meta(entry: &Entry, collection: &Collection) -> bool {
        match collection {
            Collection::Tag(tag) => entry.meta.tags.iter().any(|t| t.is_within(tag)),
            Collection::Untagged => entry.meta.tags.is_empty(),
            Collection::Person(name) => entry.meta.has_person(name),
            Collection::Thing(word) => entry.things.contains(word),
            Collection::Camera(name) => entry.is_taken_with(name),
            other => Self::belongs_by_place(entry, other),
        }
    }

    /// Whether the photo was taken in the country, town or area the
    /// collection names, or has no place when it asks for that.
    fn belongs_by_place(entry: &Entry, collection: &Collection) -> bool {
        let place = entry.place();
        let named = entry.place_name.as_ref();
        match collection {
            Collection::Country(country) => named.is_some_and(|n| &n.country == country),
            Collection::Town(town, country) => {
                named.is_some_and(|n| &n.city == town && &n.country == country)
            }
            Collection::Unplaced => place.is_none(),
            Collection::Area(bounds) => {
                place.is_some_and(|p| bounds.contains(p.latitude(), p.longitude()))
            }
            _ => false,
        }
    }
}
