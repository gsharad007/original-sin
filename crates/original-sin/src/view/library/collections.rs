//! What each collection is called, for the heading over the grid and for
//! finding one by its name.

use std::iter;

use sin_catalog::{Collection, Country, Overview, Year};

use super::sidebar::month_name;
use crate::app::library::Library;

/// A collection by name: what it is called, what kind of thing it is, and
/// how many photos it holds.
pub(crate) type Named = (String, &'static str, usize, Collection);

/// What the photos on show are called.
pub(super) fn title(library: &Library) -> String {
    let collection = &library.collection;
    named_after(collection)
        .or_else(|| happening(&library.overview, collection))
        .unwrap_or_else(|| fixed(collection).to_owned())
}

/// The name of a collection made for one name or date.
fn named_after(collection: &Collection) -> Option<String> {
    Some(match collection {
        Collection::Album(name)
        | Collection::Search(name)
        | Collection::Person(name)
        | Collection::Thing(name)
        | Collection::Camera(name)
        | Collection::Country(name)
        | Collection::Town(_, name) => name.clone(),
        Collection::Tag(tag) => tag.leaf().to_owned(),
        Collection::Folder(folder) => folder.file_name()?.to_string_lossy().into_owned(),
        Collection::Year(year) => year.to_string(),
        Collection::Month(year, month) => format!("{} {year}", month_name(*month)),
        Collection::Roughly(when) => when.to_string(),
        _ => return None,
    })
}

/// The name of the trip or event shown.
fn happening(overview: &Overview, collection: &Collection) -> Option<String> {
    let Collection::Event(first, last) = *collection else { return None };
    let trip = overview.trips.iter().find(|trip| (trip.first, trip.last) == (first, last));
    let event = overview.events.iter().find(|event| (event.first, event.last) == (first, last));
    trip.map(sin_catalog::Trip::title).or_else(|| event.map(sin_catalog::Event::title))
}

/// The collections there is one of, with their names.
const FIXED: [(&str, Collection); 12] = [
    ("All photos", Collection::All),
    ("Favourites", Collection::Favorites),
    ("Picked", Collection::Picked),
    ("Rejected", Collection::Rejected),
    ("Thrown away", Collection::Trashed),
    ("No date", Collection::Undated),
    ("Untagged", Collection::Untagged),
    ("No place", Collection::Unplaced),
    ("Blurry", Collection::Blurry),
    ("Eyes shut", Collection::ClosedEyes),
    ("Bursts", Collection::Bursts),
    ("Copies and look-alikes", Collection::Duplicates),
];

fn fixed(collection: &Collection) -> &'static str {
    if matches!(collection, Collection::OnThisDay(..)) {
        return "On this day";
    }
    FIXED.iter().find(|(_, there)| there == collection).map_or("Photos", |(name, _)| name)
}

/// Every collection with a name of its own.
pub(crate) fn named(library: &Library) -> Vec<Named> {
    let o = &library.overview;
    let mut found: Vec<Named> = one_of_each(o).collect();
    found.extend(counted(&o.albums, "Album", Collection::Album));
    found.extend(counted(&o.people, "Person", Collection::Person));
    found.extend(counted(&o.things, "Thing", Collection::Thing));
    found.extend(counted(&o.cameras, "Camera", Collection::Camera));
    found.extend(filed(o).chain(times(o)).chain(o.countries.iter().flat_map(places)));
    found
}

/// Tags and folders.
fn filed(o: &Overview) -> impl Iterator<Item = Named> {
    let tags = o
        .tags
        .iter()
        .map(|(tag, count)| (tag.as_str().to_owned(), "Tag", *count, Collection::Tag(tag.clone())));
    let folders = o.folders.iter().filter(|(folder, _)| !folder.as_os_str().is_empty());
    tags.chain(folders.map(|(folder, count)| {
        (folder.display().to_string(), "Folder", *count, Collection::Folder(folder.clone()))
    }))
}

fn counted(
    rows: &[(String, usize)],
    kind: &'static str,
    make: fn(String) -> Collection,
) -> impl Iterator<Item = Named> {
    rows.iter().map(move |(name, count)| (name.clone(), kind, *count, make(name.clone())))
}

/// The collections there is one of, but for those that are empty or only
/// there once looked for.
fn one_of_each(o: &Overview) -> impl Iterator<Item = Named> {
    let said = [o.total, o.favorites, o.picked, o.rejected, o.trashed];
    let lacking = [o.undated, o.untagged, o.unplaced];
    let judged = [o.blurry, o.closed_eyes, o.in_bursts];
    let counts = said.into_iter().chain(lacking).chain(judged);
    let rows = FIXED.into_iter().zip(counts).filter(|(_, count)| *count > 0);
    rows.map(|((name, shown), count)| (name.to_owned(), "Collection", count, shown))
}

/// Years and months, dates known only roughly, and trips, the newest first.
fn times(o: &Overview) -> impl Iterator<Item = Named> {
    let trips = o.trips.iter().rev();
    let trips = trips.map(|t| (t.title(), "Trip", t.count, Collection::Event(t.first, t.last)));
    let roughly = o.roughly.iter();
    let roughly =
        roughly.map(|&(when, n)| (when.to_string(), "Dates", n, Collection::Roughly(when)));
    o.years.iter().flat_map(months).chain(roughly).chain(trips)
}

fn months(year: &Year) -> Vec<Named> {
    let whole = (year.year.to_string(), "Year", year.count, Collection::Year(year.year));
    let months = year.months.iter().rev().map(|&(month, count)| {
        let name = format!("{} {}", month_name(month), year.year);
        (name, "Month", count, Collection::Month(year.year, month))
    });
    iter::once(whole).chain(months).collect()
}

/// A country and its towns.
fn places(country: &Country) -> Vec<Named> {
    let name = &country.name;
    let whole = (name.clone(), "Country", country.count, Collection::Country(name.clone()));
    let towns = country.towns.iter().map(|(town, count)| {
        let shown = Collection::Town(name.clone(), town.clone());
        (format!("{town}, {name}"), "Place", *count, shown)
    });
    iter::once(whole).chain(towns).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::{entry, opened};

    #[test]
    fn what_is_shown_is_named_after_itself() {
        let mut library = opened(vec![entry("trips/a.jpg", "2023:06:04 10:00:00")]);
        let named = [
            (Collection::All, "All photos"),
            (Collection::Month(2023, 6), "June 2023"),
            (Collection::Folder("trips".into()), "trips"),
            (Collection::Town("France".into(), "Paris".into()), "Paris"),
            (Collection::Paths(Vec::new().into_iter().collect()), "Photos"),
        ];
        for (collection, name) in named {
            library.collection = collection;
            assert_eq!(title(&library), name);
        }
    }

    #[test]
    fn collections_with_nothing_in_them_are_not_found() {
        let library = opened(vec![entry("trips/a.jpg", "2023:06:04 10:00:00")]);
        let names: Vec<String> = named(&library).into_iter().map(|(name, ..)| name).collect();
        for there in ["All photos", "June 2023", "2023", "trips"] {
            assert!(names.iter().any(|name| name == there), "{there} in {names:?}");
        }
        assert!(!names.iter().any(|name| name == "Favourites"));
    }
}
