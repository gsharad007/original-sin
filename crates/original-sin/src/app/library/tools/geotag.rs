//! Geotagging: placing photos where a GPS track or a phone's location
//! history was when they were taken.

use sin_catalog::gpx::Track;
use sin_catalog::{Edit, Entry, Held, Meta};
use sin_core::UtcSecond;
use time::OffsetDateTime;

use super::super::history::Step;
use super::super::{Cmd, Library, plural};
use crate::app::library::Field;
use sin_cast::SaturatingFrom;

/// What geotagging did with the photos it was given.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    placed: usize,
    /// Photos that had a place already, which they keep.
    kept: usize,
    /// Photos taken when the track knows nothing of where it was.
    missed: usize,
}

impl Library {
    pub(super) fn took_track(&mut self, track: Result<Track, String>) {
        match track {
            Ok(track) if !track.is_empty() => {
                self.notice = Some(format!("{} Choose photos and press Geotag.", loaded(&track)));
                self.track = Some(track);
            }
            Ok(_) => self.notice = Some("That file holds no timed track points.".into()),
            Err(why) => self.notice = Some(format!("Could not read the track: {why}")),
        }
    }

    /// The chosen photos in the order shown, or every one shown when fewer
    /// than two are chosen, as a track places a whole trip.
    fn along(&self) -> Vec<usize> {
        let chosen = self.targets();
        let is_wanted = |at: &usize| chosen.len() < 2 || chosen.contains(at);
        self.shown.iter().copied().filter(is_wanted).collect()
    }

    /// Places each chosen photo without a place where the track was when
    /// it was taken; photos that have a place keep it.
    pub(super) fn apply_track(&mut self) -> Vec<Cmd> {
        let Some(track) = self.track.clone() else { return Vec::new() };
        let typed = typed_clock(self.draft(Field::Clock));
        let (mut tally, mut changed) = (Tally::default(), Vec::new());
        for at in self.along() {
            changed.extend(self.place_on_track(at, &track, typed, &mut tally));
        }
        self.notice = Some(tally.notice());
        self.remember(Step::metas(changed))
    }

    fn place_on_track(
        &mut self,
        at: usize,
        track: &Track,
        typed: Option<i64>,
        tally: &mut Tally,
    ) -> Vec<(usize, Held<Meta>)> {
        let Some(entry) = self.catalog.get(at) else { return Vec::new() };
        if entry.place().is_some() {
            tally.kept += 1;
            return Vec::new();
        }
        let found =
            when_on_track(entry, track, typed).and_then(|m| track.locate_at(m, track.reach()));
        let Some(place) = found else {
            tally.missed += 1;
            return Vec::new();
        };
        let stack = self.with_partners(vec![at], false);
        let moved = self.catalog.apply(&stack, &Edit::Place(Some(place)));
        tally.placed += usize::from(moved.iter().any(|(changed, _)| *changed == at));
        moved
    }
}

impl Tally {
    fn notice(&self) -> String {
        let placed = plural(self.placed, "photo", "photos");
        let mut notice = vec![format!("Placed {placed} from the track.")];
        if self.kept > 0 {
            notice.push(format!("{} had a place already and kept it.", self.kept));
        }
        if self.missed > 0 {
            notice.push(format!("{} were taken where it does not reach.", self.missed));
        }
        notice.join(" ")
    }
}

/// What a track holds, and the years it covers.
fn loaded(track: &Track) -> String {
    let points = plural(track.points().len(), "point", "points");
    let held = match track.stays().len() {
        0 => format!("Loaded a track of {points}"),
        stays => {
            format!("Loaded {points} and {}", plural(stays, "place stayed at", "places stayed at"))
        }
    };
    let year = |at: UtcSecond| {
        OffsetDateTime::from_unix_timestamp(at.unix()).map_or(0, OffsetDateTime::year)
    };
    match track.span().map(|(a, b)| (year(a), year(b))) {
        Some((first, last)) if first == last => format!("{held} from {first}."),
        Some((first, last)) => format!("{held} from {first} to {last}."),
        None => format!("{held}."),
    }
}

/// When a photo was taken, in universal time: by the camera clock typed,
/// else by the photo's own universal time, else by the clocks the track
/// recorded where it went, else taking its clock as universal time.
fn when_on_track(entry: &Entry, track: &Track, typed: Option<i64>) -> Option<UtcSecond> {
    let is_untold = typed.is_none() && entry.meta.taken.is_none();
    if let Some(utc) = entry.facts.utc.filter(|_| is_untold) {
        return Some(utc);
    }
    let local = entry.local()?;
    let ahead = typed.or_else(|| track.ahead_at(local)).unwrap_or(0);
    Some(UtcSecond::from_unix(local.unix() - ahead))
}

/// The seconds a camera clock was said to be ahead of universal time, in
/// hours such as `2` or `-5,5`; nothing if left blank.
fn typed_clock(text: &str) -> Option<i64> {
    let text = text.trim().replace(',', ".");
    let hours: f64 = text.parse().ok().filter(|hours: &f64| hours.is_finite())?;
    Some(seconds_as_i64((hours * 3600.0).round()))
}

fn seconds_as_i64(seconds: f64) -> i64 {
    i64::saturating_from(seconds.clamp(-86_400.0, 86_400.0))
}

#[cfg(test)]
mod tests;
