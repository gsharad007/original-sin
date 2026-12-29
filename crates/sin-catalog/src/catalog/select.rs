use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Catalog, Collection, Sort, SortKey, keep_groups_together};
use crate::entry::Entry;
use crate::meta::Flag;
use crate::quality::Quality;
use crate::query::Query;
use crate::when::month_of;

impl Catalog {
    /// The entries in a collection that match the search, in the chosen order.
    pub fn select(&self, collection: &Collection, query: &Query, sort: Sort) -> Vec<usize> {
        let saved = match collection {
            Collection::Search(name) => {
                self.albums.search(name).map(|words| Query::parse(words).widened(&self.albums))
            }
            _ => None,
        };
        let query = query.clone().widened(&self.albums);
        let members = self.members(collection);
        let mut chosen: Vec<usize> = (self.entries.iter().enumerate())
            .filter(|&(at, entry)| Self::belongs((at, entry), collection, &members))
            .filter(|(_, entry)| saved.as_ref().is_none_or(|q| q.matches(entry, &self.albums)))
            .filter(|(_, entry)| query.matches(entry, &self.albums))
            .map(|(at, _)| at)
            .collect();
        self.order(&mut chosen, sort);
        if let Some(groups) = self.groups(collection) {
            let ranked = *collection == Collection::Duplicates;
            keep_groups_together(&mut chosen, groups, ranked);
        }
        chosen
    }

    /// The groups a collection is made of, if it is made of groups.
    pub fn groups(&self, collection: &Collection) -> Option<&[Vec<usize>]> {
        match collection {
            Collection::Duplicates => Some(&self.copies().groups),
            Collection::Bursts => Some(self.bursts()),
            _ => None,
        }
    }

    /// The photos of a collection that names them one by one.
    fn members(&self, collection: &Collection) -> HashSet<usize> {
        match collection {
            Collection::Paths(paths) => self.at_paths(paths.iter().map(PathBuf::as_path)),
            Collection::Album(name) => {
                self.at_paths(self.albums.members_within(name).iter().map(PathBuf::as_path))
            }
            other => self.groups(other).unwrap_or_default().iter().flatten().copied().collect(),
        }
    }

    /// The photos at these paths and their virtual copies.
    fn at_paths<'a>(&self, paths: impl Iterator<Item = &'a Path>) -> HashSet<usize> {
        let copies = |path| self.copies.get(path).into_iter().flatten().copied();
        paths.flat_map(|path| self.find(path).into_iter().chain(copies(path))).collect()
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

    pub(super) fn order(&self, chosen: &mut [usize], sort: Sort) {
        let entry = |at: usize| self.entries.get(at);
        match sort.key {
            SortKey::Date => chosen.sort_by_key(|&at| (entry(at).map(Entry::moment), at)),
            SortKey::Name => {
                chosen.sort_by_cached_key(|&at| (entry(at).map(|e| e.name().to_lowercase()), at));
            }
            SortKey::Rating => {
                chosen.sort_by_key(|&at| (entry(at).map(|e| (e.meta.rating, e.moment())), at));
            }
            SortKey::Size => chosen.sort_by_key(|&at| (entry(at).map(|e| e.facts.bytes), at)),
            SortKey::Folder => chosen.sort_by_key(|&at| entry(at).map(Entry::path)),
        }
        if sort.descending {
            chosen.reverse();
        }
    }
}
