use std::path::PathBuf;

use super::Catalog;
use super::counts::Counts;
use super::spans::Spans;
use crate::albums::Albums;
use crate::entry::Entry;
use crate::events::Event;
use crate::held::Held;
use crate::meta::{Meta, Tag};
use crate::spread;
use crate::trips::Trip;
use crate::when::When;

/// The trips, and the events and bursts.
type Outings<'a> = (&'a [Trip], (&'a [Event], &'a [Vec<usize>]));

impl Catalog {
    /// The counts the sidebar shows.
    pub fn overview(&self) -> Overview {
        let count = || {
            let counts = spread::counted(&self.entries, Counts::take, Counts::with);
            counts.finish(&self.albums)
        };
        let (mut overview, groups) = rayon::join(count, || self.outings());
        overview.count_groups(groups);
        overview
    }

    /// The trips, the events and the bursts, each found on a core of its own
    /// along the one timeline.
    pub(super) fn outings(&self) -> Outings<'_> {
        let _ = self.timeline();
        rayon::join(|| self.trips(), || rayon::join(|| self.events(), || self.bursts()))
    }

    /// Counts the photos of each day and place again, if any of these may
    /// count under others than when this was said of it.
    pub(super) fn count_moved(&self, overview: &mut Overview, before: &[(usize, Held<Meta>)]) {
        if !before.iter().any(|(at, meta)| self.has_moved(*at, meta)) {
            return;
        }
        let count = || spread::counted(&self.entries, Spans::take_kept, Spans::with);
        let (spans, groups) = rayon::join(count, || self.outings());
        overview.span(spans.finish());
        overview.count_groups(groups);
    }

    /// Whether the photo now counts under other days or places than when
    /// this was said of it.
    fn has_moved(&self, at: usize, before: &Meta) -> bool {
        self.entries.get(at).is_none_or(|Entry { meta, .. }| {
            (meta.taken, meta.place) != (before.taken, before.place)
        })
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
    /// How many a phone threw away, which no other count takes in.
    pub trashed: usize,
    /// How many have no date.
    pub undated: usize,
    /// How many have no keywords.
    pub untagged: usize,
    /// How many have no place.
    pub unplaced: usize,
    /// Each year that has photos, with its months.
    pub years: Vec<Year>,
    /// What was said of photos of which not even the year is known, such as
    /// that they are from the 1980s, with how many.
    pub roughly: Vec<(When, usize)>,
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
    /// Each album, and each it is in, with how many photos are in it and in
    /// those within it.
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

impl Overview {
    /// Takes over the counts of each day and place alone.
    pub(super) fn span(&mut self, spans: Self) {
        (self.undated, self.unplaced) = (spans.undated, spans.unplaced);
        (self.years, self.roughly) = (spans.years, spans.roughly);
        self.countries = spans.countries;
    }

    /// Lists the trips and events, and counts the photos in bursts.
    pub(super) fn count_groups(&mut self, (trips, (events, bursts)): Outings<'_>) {
        (self.trips, self.events) = (trips.to_vec(), events.to_vec());
        self.in_bursts = bursts.iter().map(Vec::len).sum();
    }

    /// Counts the photos of each album, and lists the saved searches.
    pub(super) fn count_albums(&mut self, albums: &Albums) {
        self.albums = albums.counted();
        self.searches = albums.searches().map(|(n, q)| (n.to_owned(), q.to_owned())).collect();
    }
}
