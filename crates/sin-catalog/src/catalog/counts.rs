//! Counting the photos of each year, folder, keyword and so on, for the
//! sidebar.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::hash::Hash;
use std::path::{Path, PathBuf};

use sin_core::Camera;

use super::overview::{Country, Overview, Year};
use crate::albums::Albums;
use crate::entry::Entry;
use crate::meta::{Flag, Tag};
use crate::quality::Quality;
use crate::when::{Days, When, month_of};

/// How many photos each thing has, by names the photos lend: a name kept
/// for each photo would take longer than the counting.
type Tally<'a, K = &'a str> = HashMap<K, usize>;

fn count<K: Eq + Hash>(tally: &mut Tally<'_, K>, of: K) {
    *tally.entry(of).or_default() += 1;
}

/// The counts, by name.
fn by_name(tally: Tally<'_>) -> Vec<(String, usize)> {
    let mut counts: Vec<_> = tally.into_iter().collect();
    counts.sort_unstable();
    counts.into_iter().map(|(name, count)| (name.to_owned(), count)).collect()
}

/// The counts, by the name of the camera; one spelled in two ways goes by
/// the spelling found first.
fn cameras(tally: Tally<'_, &Camera>) -> Vec<(String, usize)> {
    let mut counts: Vec<_> = tally.into_iter().collect();
    counts.sort_unstable_by_key(|(camera, _)| camera.as_str());
    counts.into_iter().map(|(camera, count)| (camera.name().to_owned(), count)).collect()
}

#[derive(Default)]
pub(super) struct Counts<'a> {
    overview: Overview,
    /// Photos of each year and month, and those of just a year.
    months: BTreeMap<(i32, Option<u8>), usize>,
    roughly: BTreeMap<Days, usize>,
    folders: Tally<'a, &'a OsStr>,
    tags: Tally<'a>,
    people: Tally<'a>,
    cameras: Tally<'a, &'a Camera>,
    things: Tally<'a>,
    towns: Tally<'a, (&'a str, &'a str)>,
}

impl<'a> Counts<'a> {
    pub(super) fn take(&mut self, entry: &'a Entry) {
        if entry.is_trashed() {
            self.overview.trashed += 1;
        } else {
            self.take_kept(entry);
        }
    }

    fn take_kept(&mut self, entry: &'a Entry) {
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
        let days = entry.days();
        o.undated += tally(days.is_none());
        if let Some(days) = days {
            self.take_days(days);
        }
        self.take_groups(entry);
    }

    /// Counts the photo in its month, else in its year, else beside those
    /// dated as roughly.
    fn take_days(&mut self, (from, to): Days) {
        if from.year() == to.year() {
            let month = month_of((from, to)).map(|(_, month)| month);
            *self.months.entry((from.year(), month)).or_default() += 1;
        } else {
            *self.roughly.entry((from, to)).or_default() += 1;
        }
    }

    fn take_groups(&mut self, entry: &'a Entry) {
        count(&mut self.folders, entry.folder().as_os_str());
        if !entry.meta.tags.is_empty() {
            let tags: BTreeSet<&str> = entry.meta.tags.iter().flat_map(Tag::and_outer).collect();
            for tag in tags {
                count(&mut self.tags, tag);
            }
        }
        self.take_labels(entry);
    }

    fn take_labels(&mut self, entry: &'a Entry) {
        entry.meta.names().into_iter().for_each(|name| count(&mut self.people, name));
        entry.facts.camera.iter().for_each(|camera| count(&mut self.cameras, camera));
        entry.things.iter().for_each(|thing| count(&mut self.things, thing));
        if let Some(name) = &entry.place_name {
            count(&mut self.towns, (&name.country, &name.city));
        }
    }

    pub(super) fn finish(self, albums: &Albums) -> Overview {
        let mut overview = self.overview;
        overview.years = years(&self.months);
        let roughly = self.roughly.into_iter();
        overview.roughly = roughly.map(|((a, b), n)| (When::Between(a, b), n)).collect();
        overview.folders = folders(&self.folders);
        let tags = by_name(self.tags).into_iter();
        overview.tags = tags.filter_map(|(tag, count)| Some((Tag::parse(&tag)?, count))).collect();
        overview.tags.sort_by(|(one, _), (other, _)| one.segments().cmp(other.segments()));
        overview.people = by_name(self.people);
        overview.cameras = cameras(self.cameras);
        overview.things = by_name(self.things);
        overview.things.sort_by_cached_key(|(thing, _)| thing.to_lowercase());
        overview.countries = countries(self.towns);
        overview.count_albums(albums);
        overview
    }
}

fn years(months: &BTreeMap<(i32, Option<u8>), usize>) -> Vec<Year> {
    let mut years: BTreeMap<i32, Year> = BTreeMap::new();
    for (&(year, month), &count) in months {
        let found = years.entry(year).or_insert_with(|| Year { year, ..Year::default() });
        found.count += count;
        found.months.extend(month.map(|month| (month, count)));
    }
    years.into_values().rev().collect()
}

/// Each folder with how many photos are in it and in those within it.
fn folders(holding: &Tally<'_, &OsStr>) -> Vec<(PathBuf, usize)> {
    let mut folders: BTreeMap<&Path, usize> = BTreeMap::new();
    for (folder, count) in holding {
        for outer in Path::new(folder).ancestors().filter(|f| !f.as_os_str().is_empty()) {
            *folders.entry(outer).or_default() += count;
        }
    }
    folders.into_iter().map(|(folder, count)| (folder.to_path_buf(), count)).collect()
}

fn countries(towns: Tally<'_, (&str, &str)>) -> Vec<Country> {
    let mut countries: BTreeMap<&str, Country> = BTreeMap::new();
    let mut towns: Vec<_> = towns.into_iter().collect();
    towns.sort_unstable();
    for ((country, town), count) in towns {
        let found = countries
            .entry(country)
            .or_insert_with(|| Country { name: country.to_owned(), ..Country::default() });
        found.count += count;
        found.towns.push((town.to_owned(), count));
    }
    countries.into_values().collect()
}
