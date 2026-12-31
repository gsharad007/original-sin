//! The photos and albums as the page asks for them.

use std::borrow::Cow;

use serde::Serialize;
use sin_catalog::{Catalog, Collection, Entry, PlaceName, Rotation};

use crate::library::{Chosen, Id, Library, Shown};
use crate::request::Request;

/// How many photos are told at once.
const AT_ONCE: usize = 300;

/// Some of the photos asked for.
#[derive(Serialize)]
struct Page<'a> {
    total: usize,
    answer: Option<&'a str>,
    photos: Vec<Photo>,
}

#[derive(Serialize)]
struct Photo {
    id: String,
    /// Another one whenever the photo is turned or edited, so the picture
    /// is asked for again.
    look: String,
    /// The day it was taken, for the headings.
    day: Option<String>,
    /// When it was taken, as far as is known.
    when: Option<String>,
    /// All that is said of it in a line: when, where and the caption.
    about: String,
    video: bool,
}

/// What there is to look through.
#[derive(Serialize)]
struct Lists<'a> {
    library: Cow<'a, str>,
    favourites: usize,
    albums: Vec<(&'a str, usize)>,
    people: &'a [(String, usize)],
    years: Vec<(i32, usize)>,
}

impl From<&Entry> for Photo {
    fn from(entry: &Entry) -> Self {
        Self {
            id: Id::from(entry.facts.content).to_string(),
            look: look(entry),
            day: entry.iso_date(),
            when: entry.when_text(),
            about: about(entry),
            video: entry.is_video(),
        }
    }
}

fn about(entry: &Entry) -> String {
    let place = entry.place_name.as_deref().map(PlaceName::label);
    let said = [entry.when_text(), place, entry.caption().map(str::to_owned)];
    said.into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ")
}

/// A short name for how a photo is turned and edited; empty if it is not.
fn look(entry: &Entry) -> String {
    let (rotation, develop) = (entry.meta.rotation, &entry.meta.develop);
    if rotation == Rotation::default() && develop.is_untouched() {
        return String::new();
    }
    let hash = blake3::hash(format!("{rotation:?} {develop:?}").as_bytes());
    hash.to_hex().chars().take(8).collect()
}

/// The photos asked for, from the one asked from.
pub(crate) fn photos(shown: &Shown, request: &Request) -> String {
    let words = request.asked("q").unwrap_or_default();
    let from = request.asked("from").and_then(|from| from.parse().ok()).unwrap_or(0);
    let chosen = shown.choose(&collection(request), words);
    written(&page(shown, &chosen, from))
}

fn page<'a>(shown: &'a Shown, chosen: &'a Chosen, from: usize) -> Page<'a> {
    let some = chosen.photos.iter().skip(from).take(AT_ONCE);
    let entries = some.filter_map(|&at| shown.library.catalog.get(at));
    Page {
        total: chosen.photos.len(),
        answer: chosen.answer.as_deref(),
        photos: entries.map(Photo::from).collect(),
    }
}

/// The photos the page wants to look among.
fn collection(request: &Request) -> Collection {
    let named = |name: &str| request.asked(name).map(str::to_owned);
    let year = named("year").and_then(|year| year.parse().ok()).map(Collection::Year);
    let favourites = named("favourites").map(|_| Collection::Favorites);
    let album = named("album").map(Collection::Album);
    let person = named("person").map(Collection::Person);
    album.or(person).or(year).or(favourites).unwrap_or(Collection::All)
}

pub(crate) fn lists(shown: &Shown) -> String {
    let Library { root, catalog: Catalog { albums, .. }, overview, .. } = &shown.library;
    written(&Lists {
        library: root.file_name().unwrap_or_default().to_string_lossy(),
        favourites: overview.favorites,
        albums: albums.names().map(|name| (name, albums.count(name))).collect(),
        people: &overview.people,
        years: overview.years.iter().map(|year| (year.year, year.count)).collect(),
    })
}

fn written(told: &impl Serialize) -> String {
    serde_json::to_string(told).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::tests::{asking, library};

    fn told(target: &str) -> Value {
        let shown = Shown::from(library());
        serde_json::from_str(&photos(&shown, &asking(target))).expect("json")
    }

    #[test]
    fn photos_are_told_newest_first_without_where_they_are() {
        let all = told("/api/photos");
        assert_eq!((&all["total"], &all["photos"][0]["day"]), (&2.into(), &"2019-06-15".into()));
        let ada = &all["photos"][1];
        assert_eq!((&ada["id"], &ada["look"]), (&"0101010101010101".into(), &"".into()));
        assert_eq!(
            (&ada["about"], &ada["video"]),
            (&"2019-06-14 \u{b7} Ada".into(), &false.into())
        );
        assert!(!all.to_string().contains("trips"), "no folder is told");
        assert_eq!(told("/api/photos?from=1")["photos"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn photos_are_looked_for_in_an_album_a_year_or_among_favourites() {
        for (asked, total) in [
            ("album=Rome", 1),
            ("album=None", 0),
            ("person=Ada", 1),
            ("year=2019", 2),
            ("year=2018", 0),
            ("favourites=1", 1),
            ("album=Rome&q=beach", 0),
        ] {
            assert_eq!(told(&format!("/api/photos?{asked}"))["total"], total, "{asked}");
        }
    }

    #[test]
    fn an_edited_photo_looks_different() {
        let mut library = library();
        let entry = library.catalog.get(0).expect("a photo").clone();
        let mut turned = entry.clone();
        turned.meta.rotation = Rotation::from_degrees(90).expect("a turn");
        assert_eq!(look(&entry), "");
        assert_eq!(look(&turned).len(), 8);
        library.root = "/home/ada/Our photos".into();
        let told: Value = serde_json::from_str(&lists(&Shown::from(library))).expect("json");
        assert_eq!(
            (&told["library"], &told["albums"][0][0]),
            (&"Our photos".into(), &"Rome".into())
        );
        assert_eq!((&told["people"][0][0], &told["years"][0][0]), (&"Ada".into(), &2019.into()));
    }
}
