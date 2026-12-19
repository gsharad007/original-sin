use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::Catalog;
use crate::albums::Albums;
use crate::entry::Entry;
use crate::events::{self, Event};
use crate::meta::{Flag, Tag};
use crate::quality::Quality;
use crate::trips::Trip;

impl Catalog {
    /// The counts the sidebar shows.
    pub fn overview(&self) -> Overview {
        let mut counts = Counts::default();
        self.entries.iter().for_each(|entry| counts.take(entry));
        let mut overview = counts.finish(&self.albums);
        overview.events = events::find(&self.entries);
        overview.trips = self.trips().to_vec();
        overview.in_bursts = self.bursts().iter().map(Vec::len).sum();
        overview
    }
}

/// The photos of one year, for the sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Year {
    /// The year.
    pub year: i32,
    /// How many photos were taken in it.
    pub count: usize,
    /// Each month, from 1 to 12, that has photos, with how many.
    pub months: Vec<(u8, usize)>,
}

/// The photos of one country, for the sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Country {
    /// The country's name.
    pub name: String,
    /// How many photos were taken in it.
    pub count: usize,
    /// Each town in it that has photos, with how many.
    pub towns: Vec<(String, usize)>,
}

/// Counts for every sidebar section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    /// How many photos the library holds.
    pub total: usize,
    /// How many are favourites.
    pub favorites: usize,
    /// How many are flagged as picks.
    pub picked: usize,
    /// How many are flagged as rejects.
    pub rejected: usize,
    /// How many have no date.
    pub undated: usize,
    /// How many have no keywords.
    pub untagged: usize,
    /// How many have no place.
    pub unplaced: usize,
    /// Each year that has photos, with its months.
    pub years: Vec<Year>,
    /// Each folder that has photos in it or below it, with how many.
    pub folders: Vec<(PathBuf, usize)>,
    /// Each keyword, and each it is nested in, with how many photos have it.
    pub tags: Vec<(Tag, usize)>,
    /// Each person named, with how many photos show them.
    pub people: Vec<(String, usize)>,
    /// Each camera, with how many photos it took.
    pub cameras: Vec<(String, usize)>,
    /// Each word a model named photos with, with how many.
    pub things: Vec<(String, usize)>,
    /// Runs of photos taken close together, oldest first.
    pub events: Vec<Event>,
    /// Days away from home, oldest first.
    pub trips: Vec<Trip>,
    /// Each country that has photos, with its towns.
    pub countries: Vec<Country>,
    /// Each album, with how many photos it holds.
    pub albums: Vec<(String, usize)>,
    /// Each saved search: its name and its words.
    pub searches: Vec<(String, String)>,
    /// Photos judged blurry.
    pub blurry: usize,
    /// Photos judged to have someone's eyes shut.
    pub closed_eyes: usize,
    /// Photos in bursts.
    pub in_bursts: usize,
}

#[derive(Default)]
struct Counts {
    overview: Overview,
    months: BTreeMap<(i32, u8), usize>,
    folders: BTreeMap<PathBuf, usize>,
    tags: BTreeMap<Tag, usize>,
    people: BTreeMap<String, usize>,
    cameras: BTreeMap<String, usize>,
    things: BTreeMap<String, usize>,
    towns: BTreeMap<(String, String), usize>,
}

impl Counts {
    fn take(&mut self, entry: &Entry) {
        let tally = |found: bool| usize::from(found);
        let o = &mut self.overview;
        o.total += 1;
        o.favorites += tally(entry.meta.favorite);
        o.picked += tally(entry.meta.flag == Flag::Picked);
        o.rejected += tally(entry.meta.flag == Flag::Rejected);
        o.untagged += tally(entry.meta.tags.is_empty());
        o.unplaced += tally(entry.place().is_none());
        o.blurry += tally(entry.quality.is_some_and(Quality::is_blurry));
        o.closed_eyes += tally(entry.quality.is_some_and(Quality::has_closed_eyes));
        match entry.date() {
            Some(date) => {
                *self.months.entry((date.year(), u8::from(date.month()))).or_default() += 1;
            }
            None => o.undated += 1,
        }
        self.take_groups(entry);
    }

    fn take_groups(&mut self, entry: &Entry) {
        for folder in entry.folder().ancestors().filter(|f| !f.as_os_str().is_empty()) {
            *self.folders.entry(folder.to_path_buf()).or_default() += 1;
        }
        let tags: BTreeSet<Tag> = entry
            .meta
            .tags
            .iter()
            .flat_map(|t| std::iter::successors(Some(t.clone()), Tag::parent))
            .collect();
        for tag in tags {
            *self.tags.entry(tag).or_default() += 1;
        }
        self.take_labels(entry);
    }

    fn take_labels(&mut self, entry: &Entry) {
        for name in entry.meta.names() {
            *self.people.entry(name.to_owned()).or_default() += 1;
        }
        if let Some(camera) = entry.camera() {
            *self.cameras.entry(camera.to_owned()).or_default() += 1;
        }
        for thing in &entry.things {
            *self.things.entry(thing.clone()).or_default() += 1;
        }
        if let Some(name) = &entry.place_name {
            *self.towns.entry((name.country.clone(), name.city.clone())).or_default() += 1;
        }
    }

    fn finish(self, albums: &Albums) -> Overview {
        let mut overview = self.overview;
        overview.years = years(&self.months);
        overview.folders = self.folders.into_iter().collect();
        overview.tags = self.tags.into_iter().collect();
        overview.people = self.people.into_iter().collect();
        overview.cameras = self.cameras.into_iter().collect();
        overview.things = self.things.into_iter().collect();
        overview.things.sort_by_cached_key(|(thing, _)| thing.to_lowercase());
        overview.countries = countries(self.towns);
        overview.albums = albums.names().map(|n| (n.to_owned(), albums.count(n))).collect();
        overview.searches = albums.searches().map(|(n, q)| (n.to_owned(), q.to_owned())).collect();
        overview
    }
}

fn years(months: &BTreeMap<(i32, u8), usize>) -> Vec<Year> {
    let mut years: BTreeMap<i32, Year> = BTreeMap::new();
    for (&(year, month), &count) in months {
        let found = years.entry(year).or_insert_with(|| Year { year, ..Year::default() });
        found.count += count;
        found.months.push((month, count));
    }
    years.into_values().rev().collect()
}

fn countries(towns: BTreeMap<(String, String), usize>) -> Vec<Country> {
    let mut countries: BTreeMap<String, Country> = BTreeMap::new();
    for ((country, town), count) in towns {
        let found = countries
            .entry(country.clone())
            .or_insert_with(|| Country { name: country, ..Country::default() });
        found.count += count;
        found.towns.push((town, count));
    }
    countries.into_values().collect()
}
