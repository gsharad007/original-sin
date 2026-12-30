//! Trips: days away from home, found from where photos were taken and
//! named by where they went. Home is where photos were taken on the most
//! days, year by year, so a move is followed.

use std::collections::BTreeMap;

use foldhash::{HashMap, HashMapExt as _};
use sin_core::Place;

use crate::entry::{Entry, PlaceName};
use crate::events;
use crate::places::distance_km;
use crate::spread::picked;
use crate::timeline::Taken;
use sin_cast::SaturatingFrom;

/// Photos taken further than this from home, in kilometres, were taken away.
pub const AWAY_KM: f64 = 50.0;
/// Photos away from home taken further apart than this are two trips.
pub const GAP_SECONDS: i64 = 3 * DAY;
/// A trip has at least this many photos placed away from home.
pub const FEWEST_AWAY: usize = 2;
/// A trip has at least this many photos in all.
pub const FEWEST: usize = 5;
/// A year with photos placed on fewer days than this takes its home from
/// every year together.
const FEWEST_DAYS: usize = 10;
/// Homes are looked for in squares this many degrees across.
const CELL_DEGREES: f64 = 0.5;
const DAY: i64 = 86_400;

/// Photos taken away from home from `first` to `last`, in seconds by the
/// photos' own clocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trip {
    /// The first photo's time.
    pub first: i64,
    /// The last photo's time.
    pub last: i64,
    /// Photos taken within it, placed or not.
    pub count: usize,
    /// Where it went, once places are named: a town, two towns, a country,
    /// or up to three countries.
    pub name: Option<String>,
    /// How far from home it went, in kilometres.
    pub farthest_km: u32,
}

impl Trip {
    /// The year it started.
    #[must_use]
    pub fn year(&self) -> i32 {
        events::day(self.first).year()
    }

    /// Its days without the year, unless it spans two.
    #[must_use]
    pub fn days(&self) -> String {
        events::days(self.first, self.last)
    }

    /// Its days with the year.
    #[must_use]
    pub fn title(&self) -> String {
        events::title(self.first, self.last)
    }
}

/// A dated photo, with how far from home it was taken if placed.
struct Photo<'a> {
    at: i64,
    from_home: Option<f64>,
    name: Option<&'a PlaceName>,
}

/// The trips among photos taken at these times, oldest first. Virtual
/// copies are left out.
#[must_use]
pub(crate) fn find(entries: &[Entry], taken: &[Taken]) -> Vec<Trip> {
    let dated: Vec<(i64, Option<Place>, Option<&PlaceName>)> = picked(taken, |_, &(taken, at)| {
        let entry = entries.get(at).filter(|entry| !entry.is_copy())?;
        Some((taken, entry.place(), entry.place_name.as_deref()))
    });
    let homes = Homes::find(dated.iter().filter_map(|&(at, place, _)| Some((at, place?))));
    let photos = picked(&dated, |_, &(at, place, name)| {
        Some(Photo { at, from_home: place.and_then(|p| homes.from(at, p)), name })
    });
    let home_country = home_country(&photos);
    runs(&photos).into_iter().filter_map(|run| run.trip(&photos, home_country)).collect()
}

/// Where photos were taken on the most days: each year's, for years with
/// enough of them, and every year's together.
struct Homes {
    by_year: BTreeMap<i32, (f64, f64)>,
    overall: Option<(f64, f64)>,
}

type Cell = (i64, i64);

/// The days photos were placed in each cell, year by year, and where in
/// each cell they were on average.
#[derive(Default)]
struct Tally {
    /// Each cell and day photos were placed in, but for those next to one
    /// another once each.
    days: Vec<(Cell, i64)>,
    sums: HashMap<Cell, (f64, f64, f64)>,
}

impl Tally {
    fn take(&mut self, at: i64, place: Place) {
        let cell = cell(place);
        let day = (cell, at.div_euclid(DAY));
        if self.days.last() != Some(&day) {
            self.days.push(day);
        }
        let sum = self.sums.entry(cell).or_default();
        *sum = (sum.0 + place.latitude(), sum.1 + place.longitude(), sum.2 + 1.0);
    }

    fn centre(&self, cell: Cell) -> Option<(f64, f64)> {
        self.sums.get(&cell).map(|&(latitude, longitude, n)| (latitude / n, longitude / n))
    }

    /// Each year, with how many days photos were placed on and on how
    /// many days in each cell.
    fn years(&self) -> Vec<Placed> {
        let year = |day: i64| events::day(day * DAY).year();
        let days = self.days.iter().map(|&(cell, day)| (year(day), cell, day));
        let mut days: Vec<(i32, Cell, i64)> = days.collect();
        days.sort_unstable();
        days.dedup();
        let mut years = Vec::new();
        for year in days.chunk_by(|a, b| a.0 == b.0) {
            let mut placed: Vec<i64> = year.iter().map(|&(_, _, day)| day).collect();
            placed.sort_unstable();
            placed.dedup();
            let Some(&(number, ..)) = year.first() else { continue };
            let runs = year.chunk_by(|a, b| a.1 == b.1);
            let cells = runs.filter_map(|run| Some((run.first()?.1, run.len())));
            years.push(Placed { year: number, days: placed.len(), cells: cells.collect() });
        }
        years
    }
}

/// A year's days with photos placed, and each cell's.
struct Placed {
    year: i32,
    days: usize,
    cells: Vec<(Cell, usize)>,
}

impl Homes {
    fn find(placed: impl Iterator<Item = (i64, Place)>) -> Self {
        let mut tally = Tally::default();
        placed.for_each(|(at, place)| tally.take(at, place));
        let years = tally.years();
        let mut all: HashMap<Cell, usize> = HashMap::new();
        for &(cell, days) in years.iter().flat_map(|year| &year.cells) {
            *all.entry(cell).or_default() += days;
        }
        let by_year = years
            .iter()
            .filter(|year| year.days >= FEWEST_DAYS)
            .filter_map(|year| {
                Some((year.year, tally.centre(busiest(year.cells.iter().copied())?)?))
            })
            .collect();
        Self { by_year, overall: busiest(all.into_iter()).and_then(|cell| tally.centre(cell)) }
    }

    /// How far from home a photo taken at `at` was taken.
    fn from(&self, at: i64, place: Place) -> Option<f64> {
        let home = self.by_year.get(&events::day(at).year()).copied().or(self.overall)?;
        Some(distance_km(home, (place.latitude(), place.longitude())))
    }
}

fn cell(place: Place) -> Cell {
    let square = |degrees: f64| i64::saturating_from((degrees / CELL_DEGREES).floor());
    (square(place.latitude()), square(place.longitude()))
}

/// The cell with the most days, the lowest on a tie.
fn busiest(cells: impl Iterator<Item = (Cell, usize)>) -> Option<Cell> {
    cells.max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|(cell, _)| cell)
}

/// The country most photos taken at home were taken in, once named.
fn home_country<'a>(photos: &[Photo<'a>]) -> Option<&'a str> {
    let home = photos.iter().filter(|p| p.from_home.is_some_and(|km| km <= AWAY_KM));
    let countries = by_count(home.filter_map(|p| Some(p.name?.country.as_str())));
    countries.first().map(|&(country, _)| country)
}

/// A run of photos away from home, by index, with the moments of the
/// nearest photos taken at home either side.
struct Run {
    away: Vec<usize>,
    home_before: Option<i64>,
    home_after: Option<i64>,
}

fn runs(photos: &[Photo<'_>]) -> Vec<Run> {
    let mut runs = Vec::new();
    let (mut open, mut last_home): (Option<Run>, Option<i64>) = (None, None);
    for (at, photo) in photos.iter().enumerate() {
        let Some(km) = photo.from_home else { continue };
        if km <= AWAY_KM {
            runs.extend(open.take().map(|run| Run { home_after: Some(photo.at), ..run }));
            last_home = Some(photo.at);
            continue;
        }
        let latest = open.as_ref().and_then(|run| run.latest(photos));
        if latest.is_some_and(|latest| photo.at - latest > GAP_SECONDS) {
            runs.extend(open.take());
        }
        let fresh = || Run { away: Vec::new(), home_before: last_home, home_after: None };
        open.get_or_insert_with(fresh).away.push(at);
    }
    runs.extend(open);
    runs
}

impl Run {
    /// When the run's last photo was taken.
    fn latest(&self, photos: &[Photo<'_>]) -> Option<i64> {
        self.away.last().and_then(|&i| photos.get(i)).map(|p| p.at)
    }

    /// The trip the run makes, if it is long enough: its first and last
    /// days, without reaching a photo taken at home.
    fn trip(&self, photos: &[Photo<'_>], home_country: Option<&str>) -> Option<Trip> {
        let (&first, &last) = (self.away.first()?, self.away.last()?);
        let start = photos.get(first)?.at.div_euclid(DAY) * DAY;
        let end = photos.get(last)?.at.div_euclid(DAY) * DAY + DAY - 1;
        let first = self.home_before.map_or(start, |home| start.max(home + 1));
        let last = self.home_after.map_or(end, |home| end.min(home - 1));
        let count =
            photos.partition_point(|p| p.at <= last) - photos.partition_point(|p| p.at < first);
        if self.away.len() < FEWEST_AWAY || count < FEWEST {
            return None;
        }
        let names: Vec<&PlaceName> =
            self.away.iter().filter_map(|&at| photos.get(at)?.name).collect();
        let far = self.away.iter().filter_map(|&at| photos.get(at)?.from_home).fold(0.0, f64::max);
        let name = name(&names, home_country);
        Some(Trip { first, last, count, name, farthest_km: kilometres(far) })
    }
}

fn kilometres(km: f64) -> u32 {
    u32::saturating_from(km.round().clamp(0.0, f64::from(u32::MAX)))
}

/// Where a trip went: the town most of its named photos were taken in,
/// else abroad the country, else its two busiest towns; or its countries,
/// up to three, when it crossed borders.
fn name(names: &[&PlaceName], home_country: Option<&str>) -> Option<String> {
    let countries = by_count(names.iter().map(|n| n.country.as_str()));
    if countries.len() > 1 {
        let top: Vec<&str> = countries.iter().take(3).map(|&(country, _)| country).collect();
        return Some(listed(&top));
    }
    let &(country, _) = countries.first()?;
    let towns = by_count(names.iter().map(|n| n.city.as_str()));
    let &(town, most) = towns.first()?;
    if most * 10 >= names.len() * 6 {
        Some(town.to_owned())
    } else if home_country != Some(country) {
        Some(country.to_owned())
    } else {
        let two: Vec<&str> = towns.iter().take(2).map(|&(town, _)| town).collect();
        Some(listed(&two))
    }
}

/// Each key with how often it came, most first, then by name.
fn by_count<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<(&'a str, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for key in keys {
        *counts.entry(key).or_default() += 1;
    }
    let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked
}

/// `A`, `A & B`, `A, B & C`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests;
