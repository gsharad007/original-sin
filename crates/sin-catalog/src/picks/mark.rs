//! What photos are called outside the library.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::albums::Albums;
use crate::catalog::Catalog;
use crate::entry::Entry;

/// How a photo is known outside the library: by how its content's hash
/// starts, and which virtual copy it is; and by its place too where another
/// file holds the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mark {
    start: [u8; 5],
    copy: u16,
    place: Option<u32>,
}

impl Mark {
    /// The mark of this photo, but for its place.
    #[must_use]
    pub fn of(entry: &Entry) -> Self {
        let bytes = entry.facts.content.as_bytes();
        let mut start = [0; 5];
        start.iter_mut().zip(bytes).for_each(|(slot, byte)| *slot = *byte);
        Self { start, copy: entry.copy, place: None }
    }

    /// The mark of this photo with its place: the FNV-1a hash of its path,
    /// the same on every computer.
    pub(super) fn placed(entry: &Entry) -> Self {
        let mix = |hash: u32, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        let place = Albums::key(entry.path()).bytes().fold(0x811C_9DC5, mix);
        Self { place: Some(place), ..Self::of(entry) }
    }

    const fn anywhere(self) -> Self {
        Self { place: None, ..self }
    }

    /// Where its photo is: the one at its place, or else the first that
    /// holds the same.
    pub(super) fn found(self, places: &BTreeMap<Self, usize>) -> Option<usize> {
        places.get(&self).or_else(|| places.get(&self.anywhere())).copied()
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '-');
        let start = parts.next().and_then(start_of)?;
        let copy = parts.next().map_or(Ok(0), str::parse).ok()?;
        let place = parts.next().map(|place| u32::from_str_radix(place, 16));
        Some(Self { start, copy, place: place.transpose().ok()? })
    }
}

fn start_of(digits: &str) -> Option<[u8; 5]> {
    let digits = Some(digits).filter(|digits| digits.len() == 10 && digits.is_ascii())?;
    let mut start = [0; 5];
    for (at, slot) in start.iter_mut().enumerate() {
        *slot = u8::from_str_radix(digits.get(at * 2..at * 2 + 2)?, 16).ok()?;
    }
    Some(start)
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.start.iter().try_for_each(|byte| write!(f, "{byte:02x}"))?;
        match (self.copy, self.place) {
            (0, None) => Ok(()),
            (copy, None) => write!(f, "-{copy}"),
            (copy, Some(place)) => write!(f, "-{copy}-{place:08x}"),
        }
    }
}

impl Catalog {
    /// The mark of each of these photos, no two the same.
    #[must_use]
    pub fn marks(&self, photos: &[usize]) -> Vec<Mark> {
        let mut held: HashMap<Mark, usize> = HashMap::new();
        for entry in self.entries() {
            *held.entry(Mark::of(entry)).or_default() += 1;
        }
        let is_alone = |mark: &Mark| held.get(mark).is_none_or(|count| *count < 2);
        let alone = |entry| Some(Mark::of(entry)).filter(is_alone);
        let entries = photos.iter().filter_map(|&at| self.get(at));
        entries.map(|entry| alone(entry).unwrap_or_else(|| Mark::placed(entry))).collect()
    }

    /// Where the photos that may be meant by these marks are, by their
    /// marks with their places, and without them the first of each.
    pub(super) fn places_of(&self, marks: impl Iterator<Item = Mark>) -> BTreeMap<Mark, usize> {
        let wanted: HashSet<Mark> = marks.map(Mark::anywhere).collect();
        // WHY: the last one of a mark is kept, which backwards is the first
        let entries = self.entries().iter().enumerate().rev();
        let meant = entries.filter(|(_, entry)| wanted.contains(&Mark::of(entry)));
        meant.flat_map(|(at, e)| [(Mark::placed(e), at), (Mark::of(e), at)]).collect()
    }
}
