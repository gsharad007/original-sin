//! Watch them grow: the photos of one person to make a video of, oldest
//! first, each with where their face is.
//!
//! One photo a day at most, so a day of fifty photos does not crowd out a
//! year of one a month; the one where their face is largest, with eyes
//! open and sharpest. Faces too small to fill a frame are left out.

use sin_core::LocalSecond;

use crate::when::{Days, When, days_text, whole_month};
use crate::{Area, Entry};

/// A video holds no more photos than this; past it, the days are taken
/// evenly from first to last.
pub const MOST: usize = 600;
/// Faces narrower than this share of their photo are left out.
pub const SMALLEST: f64 = 0.04;

/// Photos known to be of no closer than this many days are left out.
const VAGUEST: i64 = 366;

/// A photo of the person: where it is in the catalog, their face on it,
/// and when it was taken by its own clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    /// Where the photo is in the catalog.
    pub at: usize,
    /// Their face on it.
    pub face: Area,
    /// When it was taken by its own clock.
    pub taken: When,
}

impl Grown {
    /// The month and year it was taken: "May 2024".
    #[must_use]
    pub fn when(&self) -> String {
        self.days().map(whole_month).map(days_text).unwrap_or_default()
    }

    /// The days it may have been taken on.
    #[must_use]
    pub fn days(&self) -> Option<Days> {
        self.taken.days()
    }
}

/// The photos of `name` to watch grow, oldest first: dated photos, not
/// copies, videos, rejected or thrown away by a phone, where their face is marked; one a day, at
/// most [`MOST`].
#[must_use]
pub fn photos(entries: &[Entry], name: &str) -> Vec<Grown> {
    let mut found: Vec<(Grown, Rank)> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.is_copy() && !entry.is_video())
        .filter(|(_, entry)| !entry.is_rejected() && !entry.is_trashed())
        .filter_map(|(at, entry)| {
            let face = face_of(entry, name)?;
            Some((Grown { at, face, taken: taken(entry)? }, rank(entry, face)))
        })
        .collect();
    found.sort_by_key(|(grown, _)| (grown.taken.start(), grown.at));
    evenly(best_each_day(found), MOST)
}

/// When the photo was taken, if that is known within a year.
fn taken(entry: &Entry) -> Option<When> {
    let moment = || entry.taken().map(|at| When::At(LocalSecond::from_unix(at)));
    let within = |when: &When| when.days().is_some_and(|(a, b)| (b - a).whole_days() <= VAGUEST);
    entry.when().or_else(moment).filter(within)
}

/// Whether both were taken on the same day, as far as is known.
fn is_same_day(one: &Grown, other: &Grown) -> bool {
    let day = |grown: &Grown| grown.taken.moment().and_then(LocalSecond::date);
    day(one).is_some_and(|known| day(other) == Some(known))
}

/// The person's largest marked face on the photo, if wide enough.
fn face_of(entry: &Entry, name: &str) -> Option<Area> {
    let faces = entry.meta.people.iter().filter(|face| face.name == name);
    let largest = faces.filter_map(|face| face.area).max_by_key(|area| size(*area))?;
    (largest.fractions()[2] >= SMALLEST).then_some(largest)
}

/// How good a photo of the person is: eyes open, then the larger face,
/// then the sharper photo.
type Rank = (bool, u32, u16);

fn rank(entry: &Entry, face: Area) -> Rank {
    let quality = entry.quality.as_ref();
    let open = quality.is_none_or(|quality| quality.eyes_closed == 0);
    (open, size(face), quality.map_or(0, |quality| quality.sharpness))
}

fn size(area: Area) -> u32 {
    u32::from(area.w) * u32::from(area.h)
}

/// The best photo of each day, in order.
fn best_each_day(found: Vec<(Grown, Rank)>) -> Vec<Grown> {
    let mut best: Vec<(Grown, Rank)> = Vec::new();
    for (grown, rank) in found {
        match best.last_mut() {
            Some((last, kept)) if is_same_day(last, &grown) => {
                if rank > *kept {
                    (*last, *kept) = (grown, rank);
                }
            }
            _ => best.push((grown, rank)),
        }
    }
    best.into_iter().map(|(grown, _)| grown).collect()
}

/// At most `most` of them, taken evenly from first to last.
fn evenly(all: Vec<Grown>, most: usize) -> Vec<Grown> {
    if all.len() <= most || most < 2 {
        return all.into_iter().take(most.max(1)).collect();
    }
    let last = all.len() - 1;
    (0..most).filter_map(|n| all.get(n * last / (most - 1)).copied()).collect()
}

#[cfg(test)]
mod tests;
