//! Bringing the counts up to date from the photos that changed alone.

use super::Catalog;
use super::counts::{Counts, NUMBERS, folded};
use super::overview::Overview;
use super::spans::Spans;
use super::words::{by_segments, replace};
use crate::albums::Albums;
use crate::entry::Entry;
use crate::held::Held;
use crate::meta::Meta;
use crate::spread::{self, picked};

impl Catalog {
    /// Brings the counts up to date, now that the photos have these among
    /// them in place of those there were `before`.
    pub fn count_change(&self, overview: &mut Overview, (before, now): (&[Entry], &[Entry])) {
        if before.len().max(now.len()) > self.len() / 2 {
            *overview = self.overview();
            return;
        }
        overview.exchange_all(counted(before), counted(now));
        overview.count_groups(self.outings());
        overview.count_albums(&self.albums);
    }

    /// Brings the counts up to date, now that what is said of these photos
    /// is no longer this, or that an album has changed.
    pub fn recount(&self, overview: &mut Overview, before: &[(usize, Held<Meta>)]) {
        if before.len() > self.len() / 2 {
            *overview = self.overview();
            return;
        }
        let now = picked(before, |_, (at, _)| self.entries.get(*at).cloned());
        overview.exchange(counted(&self.as_said(before)), counted(&now));
        self.count_moved(overview, before);
        overview.count_albums(&self.albums);
    }

    /// These photos as they were when this was said of them.
    fn as_said(&self, before: &[(usize, Held<Meta>)]) -> Vec<Entry> {
        let was = |(at, meta): &(usize, Held<Meta>)| {
            Some(Entry { meta: meta.clone(), ..self.entries.get(*at)?.clone() })
        };
        picked(before, |_, before| was(before))
    }
}

fn counted(entries: &[Entry]) -> Overview {
    spread::counted(entries, Counts::take, Counts::with).finish(&Albums::default())
}

impl Overview {
    /// Takes out what is counted `before` and puts in what is counted `now`,
    /// days and places too, for which every town is gone through.
    fn exchange_all(&mut self, before: Self, now: Self) {
        let spans = Spans::told(self).with(Spans::told(&now)).without(Spans::told(&before));
        self.span(spans.finish());
        self.exchange(before, now);
    }

    /// Takes out what is counted `before` and puts in what is counted `now`,
    /// but for days and places.
    fn exchange(&mut self, mut before: Self, mut now: Self) {
        self.exchange_numbers(&mut before, &mut now);
        replace(&mut self.folders, (before.folders, now.folders), Ord::cmp);
        replace(&mut self.tags, (before.tags, now.tags), by_segments);
        replace(&mut self.people, (before.people, now.people), Ord::cmp);
        replace(&mut self.cameras, (before.cameras, now.cameras), |a, b| folded(a, b));
        let things = |one: &String, other: &String| folded(one, other).then_with(|| one.cmp(other));
        replace(&mut self.things, (before.things, now.things), things);
    }

    fn exchange_numbers(&mut self, before: &mut Self, now: &mut Self) {
        for number in NUMBERS {
            let count = number(self);
            *count = (*count + *number(now)).saturating_sub(*number(before));
        }
    }
}
