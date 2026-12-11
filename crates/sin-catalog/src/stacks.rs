//! Files that are one photo: a RAW+JPEG pair, or a Live Photo and its video.
//!
//! A camera's raw file and the JPEG it made at the same moment, and an
//! iPhone's Live Photo with its few seconds of video, share a folder and a
//! name, and differ only in extension.
//!
//! The JPEG or HEIC is the stack's cover, the photo shown for it; the
//! others are its partners. A name shared by two JPEGs, or a partner
//! taken more than a day apart from the cover (a camera's counter that
//! went round), makes no stack.

use std::collections::HashMap;
use std::path::Path;

use crate::Entry;

/// What a file is to its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The JPEG or HEIC shown for the stack.
    Cover,
    /// The camera's raw file.
    Raw,
    /// A Live Photo's video.
    Live,
}

/// The most a Live Photo's video weighs: three seconds even in 4K are a
/// fraction of this, while a real video of its own is usually more.
const LIVE_BYTES: u64 = 50 << 20;
/// How far apart, at most, a cover and its partner were taken.
const SAME_MOMENT: i64 = 86_400;

const COVERS: &[&str] = &["jpg", "jpeg", "heic", "heif", "hif"];
const RAWS: &[&str] = &["dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef"];
const LIVES: &[&str] = &["mov", "mp4"];

/// Every stack in a catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stacks {
    /// Each cover with its partners, in catalog order.
    partners: HashMap<usize, Vec<usize>>,
    /// Each partner's cover.
    covers: HashMap<usize, usize>,
}

impl Stacks {
    /// The stacks among `entries`, by position.
    pub fn find(entries: &[Entry]) -> Self {
        let mut named: HashMap<(&Path, String), Vec<usize>> = HashMap::new();
        for (at, entry) in entries.iter().enumerate().filter(|(_, entry)| !entry.is_copy()) {
            if let Some(stem) = entry.path().file_stem() {
                let key = (entry.folder(), stem.to_string_lossy().to_lowercase());
                named.entry(key).or_default().push(at);
            }
        }
        let mut stacks = Self::default();
        for members in named.values().filter(|members| members.len() > 1) {
            stacks.take(entries, members);
        }
        stacks
    }

    /// Makes a stack of files sharing a name, if they make one.
    fn take(&mut self, entries: &[Entry], members: &[usize]) {
        let covers: Vec<usize> =
            members.iter().copied().filter(|&at| part(&entries[at]) == Some(Part::Cover)).collect();
        let [cover] = covers[..] else { return };
        let mut partners: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&at| at != cover && fits(&entries[cover], &entries[at]))
            .collect();
        if partners.is_empty() {
            return;
        }
        partners.sort_unstable();
        for &partner in &partners {
            self.covers.insert(partner, cover);
        }
        self.partners.insert(cover, partners);
    }

    pub fn is_empty(&self) -> bool {
        self.partners.is_empty()
    }

    /// The files kept with a cover; none for anything else.
    pub fn partners(&self, cover: usize) -> &[usize] {
        self.partners.get(&cover).map_or(&[], Vec::as_slice)
    }

    /// The cover a partner is kept with.
    pub fn cover_of(&self, partner: usize) -> Option<usize> {
        self.covers.get(&partner).copied()
    }

    /// Every file in the stack `at` belongs to, cover first; just `at`
    /// when it is in none.
    pub fn members(&self, at: usize) -> Vec<usize> {
        let cover = self.cover_of(at).unwrap_or(at);
        std::iter::once(cover).chain(self.partners(cover).iter().copied()).collect()
    }

    /// Takes out of `shown` the partners whose cover is shown, so each
    /// stack shows once. A partner shown without its cover stays.
    pub fn hide(&self, shown: &mut Vec<usize>) {
        if self.is_empty() {
            return;
        }
        let present: std::collections::HashSet<usize> = shown.iter().copied().collect();
        shown.retain(|at| self.cover_of(*at).is_none_or(|cover| !present.contains(&cover)));
    }

    /// How many stacks there are.
    pub fn len(&self) -> usize {
        self.partners.len()
    }
}

/// What a file can be in a stack, by its extension.
pub fn part(entry: &Entry) -> Option<Part> {
    let extension = entry.path().extension()?.to_string_lossy().to_lowercase();
    let is_in = |names: &[&str]| names.contains(&extension.as_str());
    if is_in(COVERS) {
        Some(Part::Cover)
    } else if is_in(RAWS) {
        Some(Part::Raw)
    } else if is_in(LIVES) && entry.facts.bytes <= LIVE_BYTES {
        Some(Part::Live)
    } else {
        None
    }
}

/// Whether `partner` belongs with `cover`: a raw file or a Live Photo's
/// video, taken within a day of it when both say when.
fn fits(cover: &Entry, partner: &Entry) -> bool {
    let close = match (cover.local(), partner.local()) {
        (Some(a), Some(b)) => (a.unix() - b.unix()).abs() <= SAME_MOMENT,
        _ => true,
    };
    matches!(part(partner), Some(Part::Raw | Part::Live)) && close
}

#[cfg(test)]
mod tests;
