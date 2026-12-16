//! Watch them grow: the photos of one person to make a video of, oldest
//! first, each with where their face is.
//!
//! One photo a day at most, so a day of fifty photos does not crowd out a
//! year of one a month; the one where their face is largest, with eyes
//! open and sharpest. Faces too small to fill a frame are left out.

use crate::events::day;
use crate::{Area, Entry, Flag};

/// A video holds no more photos than this; past it, the days are taken
/// evenly from first to last.
pub const MOST: usize = 600;
/// Faces narrower than this share of their photo are left out.
pub const SMALLEST: f64 = 0.04;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A photo of the person: where it is in the catalog, their face on it,
/// and when it was taken, in seconds by its own clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    pub at: usize,
    pub face: Area,
    pub taken: i64,
}

impl Grown {
    /// The month and year it was taken: "May 2024".
    #[must_use]
    pub fn when(&self) -> String {
        let date = day(self.taken);
        format!("{} {}", MONTHS[usize::from(u8::from(date.month())) - 1], date.year())
    }
}

/// The photos of `name` to watch grow, oldest first: dated photos, not
/// copies, videos or rejected, where their face is marked; one a day, at
/// most [`MOST`].
#[must_use]
pub fn photos(entries: &[Entry], name: &str) -> Vec<Grown> {
    let mut found: Vec<(Grown, Rank)> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.is_copy() && !entry.is_video())
        .filter(|(_, entry)| entry.meta.flag != Flag::Rejected)
        .filter_map(|(at, entry)| {
            let face = face_of(entry, name)?;
            Some((Grown { at, face, taken: entry.taken()? }, rank(entry, face)))
        })
        .collect();
    found.sort_by_key(|(grown, _)| (grown.taken, grown.at));
    evenly(best_each_day(found), MOST)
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
            Some((last, kept)) if day(last.taken) == day(grown.taken) => {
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
