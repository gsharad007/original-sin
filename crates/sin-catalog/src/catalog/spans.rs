//! Counting the photos of each year, month, country and town, which is all
//! that a photo given another date or place counts under differently.

use std::collections::BTreeMap;

use super::counts::{Tally, count, joined, without};
use super::overview::{Country, Overview, Year};
use crate::entry::Entry;
use crate::when::{Days, When, month_of};

/// When and where some photos were taken.
#[derive(Default)]
pub(super) struct Spans<'a> {
    undated: usize,
    unplaced: usize,
    /// Photos of each year and month, and those of just a year.
    months: Tally<'a, (i32, Option<u8>)>,
    roughly: Tally<'a, Days>,
    towns: Tally<'a, (&'a str, &'a str)>,
}

impl<'a> Spans<'a> {
    /// Counts the photo, unless a phone threw it away.
    pub(super) fn take_kept(&mut self, entry: &'a Entry) {
        if !entry.is_trashed() {
            self.take(entry);
        }
    }

    pub(super) fn take(&mut self, entry: &'a Entry) {
        self.unplaced += usize::from(entry.place().is_none());
        match entry.days() {
            Some(days) => self.take_days(days),
            None => self.undated += 1,
        }
        if let Some(name) = &entry.place_name {
            count(&mut self.towns, (&name.country, &name.city));
        }
    }

    /// Counts the photo in its month, else in its year, else beside those
    /// dated as roughly.
    fn take_days(&mut self, (from, to): Days) {
        if from.year() == to.year() {
            let month = month_of((from, to)).map(|(_, month)| month);
            count(&mut self.months, (from.year(), month));
        } else {
            count(&mut self.roughly, (from, to));
        }
    }

    /// The counts of some photos with those of the photos after them.
    pub(super) fn with(self, other: Self) -> Self {
        Self {
            undated: self.undated + other.undated,
            unplaced: self.unplaced + other.unplaced,
            months: joined(self.months, other.months),
            roughly: joined(self.roughly, other.roughly),
            towns: joined(self.towns, other.towns),
        }
    }

    /// The counts of some photos without those of these among them.
    pub(super) fn without(self, some: Self) -> Self {
        Self {
            undated: self.undated.saturating_sub(some.undated),
            unplaced: self.unplaced.saturating_sub(some.unplaced),
            months: without(self.months, some.months),
            roughly: without(self.roughly, some.roughly),
            towns: without(self.towns, some.towns),
        }
    }

    /// The counts the sidebar shows.
    pub(super) fn told(overview: &'a Overview) -> Self {
        let roughly = overview.roughly.iter().filter_map(|(when, n)| Some((when.days()?, *n)));
        Self {
            undated: overview.undated,
            unplaced: overview.unplaced,
            months: overview.years.iter().flat_map(months_of).collect(),
            roughly: roughly.collect(),
            towns: overview.countries.iter().flat_map(towns_of).collect(),
        }
    }

    /// The counts as the sidebar shows them, all others left at nothing.
    pub(super) fn finish(self) -> Overview {
        Overview {
            undated: self.undated,
            unplaced: self.unplaced,
            years: years(self.months.into_iter().collect()),
            roughly: roughly(self.roughly.into_iter().collect()),
            countries: countries(self.towns.into_iter().collect()),
            ..Overview::default()
        }
    }
}

/// How many photos are of each month of the year, and of the year alone.
fn months_of(year: &Year) -> impl Iterator<Item = ((i32, Option<u8>), usize)> + '_ {
    let dated: usize = year.months.iter().map(|(_, count)| count).sum();
    let undated = ((year.year, None), year.count.saturating_sub(dated));
    let months = year.months.iter().map(|&(month, count)| ((year.year, Some(month)), count));
    months.chain([undated])
}

fn towns_of(country: &Country) -> impl Iterator<Item = ((&str, &str), usize)> {
    let name = country.name.as_str();
    country.towns.iter().map(move |(town, count)| ((name, town.as_str()), *count))
}

fn roughly(days: BTreeMap<Days, usize>) -> Vec<(When, usize)> {
    days.into_iter().map(|((from, to), count)| (When::Between(from, to), count)).collect()
}

fn years(months: BTreeMap<(i32, Option<u8>), usize>) -> Vec<Year> {
    let mut years: BTreeMap<i32, Year> = BTreeMap::new();
    for ((year, month), count) in months {
        let found = years.entry(year).or_insert_with(|| Year { year, ..Year::default() });
        found.count += count;
        found.months.extend(month.map(|month| (month, count)));
    }
    years.into_values().rev().collect()
}

fn countries(towns: BTreeMap<(&str, &str), usize>) -> Vec<Country> {
    let mut countries: BTreeMap<&str, Country> = BTreeMap::new();
    for ((name, town), count) in towns {
        let new = || Country { name: name.to_owned(), ..Country::default() };
        let found = countries.entry(name).or_insert_with(new);
        found.count += count;
        found.towns.push((town.to_owned(), count));
    }
    countries.into_values().collect()
}
