//! Counting the photos of each year, folder, keyword and so on, for the
//! sidebar.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::hash::Hash;
use std::path::{Path, PathBuf};

use foldhash::{HashMap, HashMapExt as _};
use rayon::slice::ParallelSliceMut as _;
use sin_core::Camera;

use super::overview::Overview;
use super::spans::Spans;
use super::words::Words;
use crate::albums::Albums;
use crate::entry::Entry;
use crate::meta::Flag;
use crate::quality::Quality;

/// How many photos each thing has, by names the photos lend: a name kept
/// for each photo would take longer than the counting.
pub(super) type Tally<'a, K = &'a str> = HashMap<K, usize>;

pub(super) fn count<K: Eq + Hash>(tally: &mut Tally<'_, K>, of: K) {
    *tally.entry(of).or_default() += 1;
}

/// The counts of some photos with those of the photos after them.
pub(super) fn joined<'a, K: Eq + Hash>(mut one: Tally<'a, K>, other: Tally<'a, K>) -> Tally<'a, K> {
    for (of, count) in other {
        *one.entry(of).or_default() += count;
    }
    one
}

/// The counts, by name.
pub(super) fn by_name(tally: Tally<'_>) -> Vec<(String, usize)> {
    let mut counts: Vec<_> = tally.into_iter().collect();
    counts.sort_unstable();
    counts.into_iter().map(|(name, count)| (name.to_owned(), count)).collect()
}

/// The counts of some photos without those of these among them; what none has
/// any more goes.
pub(super) fn without<'a, K: Eq + Hash>(mut all: Tally<'a, K>, some: Tally<'_, K>) -> Tally<'a, K> {
    for (of, fewer) in some {
        all.entry(of).and_modify(|count| *count = count.saturating_sub(fewer));
    }
    all.retain(|_, count| *count > 0);
    all
}

/// Two names in the order of a list that goes by neither's case.
pub(super) fn folded(one: &str, other: &str) -> Ordering {
    one.to_lowercase().cmp(&other.to_lowercase())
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
    spans: Spans<'a>,
    folders: Tally<'a, &'a OsStr>,
    words: Words<'a>,
    cameras: Tally<'a, &'a Camera>,
    things: Tally<'a>,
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
        o.blurry += tally(entry.quality.is_some_and(Quality::is_blurry));
        o.closed_eyes += tally(entry.quality.is_some_and(Quality::has_closed_eyes));
        self.spans.take(entry);
        self.take_groups(entry);
    }

    fn take_groups(&mut self, entry: &'a Entry) {
        count(&mut self.folders, entry.folder().as_os_str());
        self.words.take(&entry.meta);
        entry.facts.camera.iter().for_each(|camera| count(&mut self.cameras, camera));
        entry.things.iter().for_each(|thing| count(&mut self.things, thing));
    }

    /// The counts of some photos with those of the photos after them.
    pub(super) fn with(self, other: Self) -> Self {
        Self {
            overview: summed(self.overview, other.overview),
            spans: self.spans.with(other.spans),
            folders: joined(self.folders, other.folders),
            words: self.words.with(other.words),
            cameras: joined(self.cameras, other.cameras),
            things: joined(self.things, other.things),
        }
    }

    pub(super) fn finish(self, albums: &Albums) -> Overview {
        let mut overview = self.overview;
        overview.span(self.spans.finish());
        overview.folders = folders(&self.folders);
        overview.untagged = self.words.untagged;
        (overview.tags, overview.people) = self.words.finish();
        overview.cameras = cameras(self.cameras);
        overview.things = by_name(self.things);
        overview.things.sort_by_cached_key(|(thing, _)| thing.to_lowercase());
        overview.count_albums(albums);
        overview
    }
}

/// Every count that is one number and hangs on neither dates nor places.
pub(super) const NUMBERS: [fn(&mut Overview) -> &mut usize; 8] = [
    |counts| &mut counts.total,
    |counts| &mut counts.favorites,
    |counts| &mut counts.picked,
    |counts| &mut counts.rejected,
    |counts| &mut counts.trashed,
    |counts| &mut counts.untagged,
    |counts| &mut counts.blurry,
    |counts| &mut counts.closed_eyes,
];

/// The counts that are one number each, of some photos and of more.
fn summed(mut one: Overview, mut more: Overview) -> Overview {
    for number in NUMBERS {
        *number(&mut one) += *number(&mut more);
    }
    one
}

/// Each folder with how many photos are in it and in those within it.
fn folders(holding: &Tally<'_, &OsStr>) -> Vec<(PathBuf, usize)> {
    let mut within: Tally<'_, &OsStr> = Tally::new();
    for (folder, count) in holding {
        for outer in Path::new(folder).ancestors().filter(|f| !f.as_os_str().is_empty()) {
            *within.entry(outer.as_os_str()).or_default() += count;
        }
    }
    let mut folders: Vec<(&Path, usize)> =
        within.into_iter().map(|(folder, count)| (Path::new(folder), count)).collect();
    folders.par_sort_unstable();
    folders.into_iter().map(|(folder, count)| (folder.to_path_buf(), count)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_no_photo_has_any_more_is_not_counted() {
        let (all, some) =
            (Tally::from_iter([("a", 1), ("b", 2)]), Tally::from_iter([("a", 1), ("b", 1)]));
        assert_eq!(without(all, some), Tally::from_iter([("b", 1)]));
    }
}
