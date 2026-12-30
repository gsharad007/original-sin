//! Files that are one photo: a RAW+JPEG pair, or a Live Photo and its video.
//!
//! A camera's raw file and the JPEG it made at the same moment, and an
//! iPhone's Live Photo with its few seconds of video, share a folder and a
//! name, and differ only in extension. A Live Photo's picture and video
//! also carry one identifier, which pairs them whatever their names and
//! keeps a video that only shares a name from being paired.
//!
//! The JPEG or HEIC is the stack's cover, the photo shown for it; the
//! others are its partners. A name shared by two JPEGs, or a partner
//! taken more than a day apart from the cover (a camera's counter that
//! went round), makes no stack.

use std::path::PathBuf;

use foldhash::{HashMap, HashSet};
use sin_core::{LiveId, MediaKind};

use crate::Entry;
use crate::spread::picked;

mod alike;

use alike::{Lowered, groups};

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

/// How far apart, at most, a cover and its partner were taken.
const SAME_MOMENT: i64 = 86_400;

const COVERS: &[&str] = &["jpg", "jpeg", "heic", "heif", "hif"];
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
    /// The stacks among `entries`, by position: first the files of a
    /// folder sharing a Live Photo identifier, then those sharing a name.
    #[must_use]
    pub fn find(entries: &[Entry]) -> Self {
        let mut stacks = Self::default();
        stacks.find_among(entries, &(0..entries.len()).collect::<Vec<_>>());
        stacks
    }

    /// Makes the stacks among the files at these places.
    fn find_among(&mut self, entries: &[Entry], among: &[usize]) {
        for members in groups((entries, among), |entry| entry.facts.live) {
            self.take(entries, &members);
        }
        for members in groups((entries, among), |entry| entry.path().file_stem().map(Lowered)) {
            self.take(entries, &members);
        }
    }

    /// The stacks once more among `entries`, of which only files in these
    /// folders have come, gone or changed their names or times.
    pub(crate) fn again_in(&self, entries: &[Entry], folders: &HashSet<PathBuf>) -> Self {
        let is_there = |entry: &Entry| folders.contains(entry.folder());
        let there: Vec<usize> = picked(entries, |at, entry| is_there(entry).then_some(at));
        let is_apart = |cover: &usize| entries.get(*cover).is_some_and(|entry| !is_there(entry));
        let mut stacks = self.clone();
        stacks.partners.retain(|cover, _| is_apart(cover));
        stacks.covers.retain(|_, cover| is_apart(cover));
        stacks.find_among(entries, &there);
        stacks
    }

    /// The stacks as `moved` says where each file is now; one some of whose
    /// files are gone is left to be made again.
    pub(crate) fn moved(self, moved: impl Fn(usize) -> Option<usize>) -> Self {
        let partners = self.partners.into_iter().filter_map(|(cover, partners)| {
            Some((moved(cover)?, partners.into_iter().filter_map(&moved).collect()))
        });
        let covers = self.covers.into_iter();
        let covers = covers.filter_map(|(at, cover)| Some((moved(at)?, moved(cover)?)));
        Self { partners: partners.collect(), covers: covers.collect() }
    }

    /// Makes a stack of files sharing a name or an identifier, if they
    /// make one, of those not already in one.
    fn take(&mut self, entries: &[Entry], members: &[usize]) {
        let is_cover = |at: &usize| entries.get(*at).and_then(part) == Some(Part::Cover);
        let covers: Vec<usize> = members.iter().copied().filter(is_cover).collect();
        let [cover] = covers[..] else { return };
        let partners = self.fresh_partners(entries, members, cover);
        if partners.is_empty() {
            return;
        }
        self.covers.extend(partners.iter().map(|&partner| (partner, cover)));
        let kept = self.partners.entry(cover).or_default();
        kept.extend(partners);
        kept.sort_unstable();
    }

    /// The members, other than `cover` and those already stacked, that fit
    /// with it.
    fn fresh_partners(&self, entries: &[Entry], members: &[usize], cover: usize) -> Vec<usize> {
        let Some(main) = entries.get(cover) else { return Vec::new() };
        let is_free = |at: &usize| *at != cover && !self.covers.contains_key(at);
        let fits = |at: &usize| entries.get(*at).is_some_and(|entry| fits(main, entry));
        members.iter().copied().filter(is_free).filter(fits).collect()
    }

    /// Whether a cover is gone and one of its partners is not.
    pub(crate) fn are_parted(&self, is_gone: impl Fn(usize) -> bool) -> bool {
        self.covers.iter().any(|(partner, cover)| is_gone(*cover) && !is_gone(*partner))
    }

    /// Whether no files are stacked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.partners.is_empty()
    }

    /// The files kept with a cover; none for anything else.
    pub fn partners(&self, cover: usize) -> &[usize] {
        self.partners.get(&cover).map_or(&[], Vec::as_slice)
    }

    /// The cover a partner is kept with.
    #[must_use]
    pub fn cover_of(&self, partner: usize) -> Option<usize> {
        self.covers.get(&partner).copied()
    }

    /// Every file in the stack `at` belongs to, cover first; just `at`
    /// when it is in none.
    #[must_use]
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
        let covers = shown.iter().copied().filter(|at| self.partners.contains_key(at));
        let present: HashSet<usize> = covers.collect();
        shown.retain(|at| self.cover_of(*at).is_none_or(|cover| !present.contains(&cover)));
    }

    /// How many stacks there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.partners.len()
    }
}

/// What a file can be in a stack, by its extension.
#[must_use]
pub fn part(entry: &Entry) -> Option<Part> {
    let extension = entry.path().extension()?;
    let is_in = |names: &[&str]| names.iter().any(|name| extension.eq_ignore_ascii_case(name));
    if is_in(COVERS) {
        Some(Part::Cover)
    } else if MediaKind::is_raw(entry.path()) {
        Some(Part::Raw)
    } else if is_in(LIVES) && entry.facts.bytes <= LiveId::MOST_VIDEO_BYTES {
        Some(Part::Live)
    } else {
        None
    }
}

/// Whether `partner` belongs with `cover`: a raw file or a Live Photo's
/// video, taken within a day of it when both say when, and not saying it
/// is another photo's.
fn fits(cover: &Entry, partner: &Entry) -> bool {
    let close = match (cover.local(), partner.local()) {
        (Some(a), Some(b)) => (a.unix() - b.unix()).abs() <= SAME_MOMENT,
        _ => true,
    };
    let agree = !matches!((cover.facts.live, partner.facts.live), (Some(a), Some(b)) if a != b);
    matches!(part(partner), Some(Part::Raw | Part::Live)) && close && agree
}

#[cfg(test)]
mod tests;
