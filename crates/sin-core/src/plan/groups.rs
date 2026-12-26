//! Files of a Takeout of which one is enough: those with the same bytes,
//! and a motion photo with the clip it holds.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;

use super::{Choice, Decisions, Item};
use crate::facts::MediaKind;
use crate::verdict::Verdict;

/// The most files from one to the one judged for it: a copy, its clip and
/// the photo.
const LINKS: usize = 4;

/// The files that stand for one another, by where they are in the plan.
#[derive(Clone, Debug)]
pub(super) struct Groups {
    /// The file judged for each file.
    judged: Vec<usize>,
    /// Those a file is judged for, itself first; none for one alone.
    members: HashMap<usize, Vec<usize>>,
}

impl Groups {
    pub(super) fn of(items: &[Item]) -> Self {
        let places = items.iter().enumerate().map(|(at, item)| (item.path.as_os_str(), at));
        let places = places.collect();
        let judged = (0..items.len()).map(|at| judged_for(items, &places, at));
        let judged: Vec<usize> = judged.collect();
        Self { members: members(&judged), judged }
    }

    /// Every file a choice for this one may tell on, itself among them.
    pub(super) fn tied(&self, at: usize) -> Vec<usize> {
        let judged = self.judged.get(at).copied().unwrap_or(at);
        self.members.get(&judged).cloned().unwrap_or_else(|| vec![at])
    }

    /// Each file that may yet stand in for the one judged, with that one.
    pub(super) fn stand_ins(&self, items: &[Item]) -> Vec<(usize, usize)> {
        let others = self.judged.iter().copied().enumerate().filter(|(at, judged)| at != judged);
        let both = |(at, judged): (usize, usize)| items.get(at).zip(items.get(judged));
        others.filter(|&pair| both(pair).is_some_and(|(item, of)| may_stand_in(item, of))).collect()
    }

    /// The file copied in the place of the one at a place, or that one
    /// itself when it is copied for others; none when it is judged alone.
    pub(super) fn instead(
        &self,
        (items, decisions): (&[Item], &Decisions),
        at: usize,
    ) -> Option<usize> {
        let judged = self.judged.get(at).copied().filter(|judged| *judged != at)?;
        let is_kept = |at: &usize| {
            let item = items.get(*at).filter(|item| *at == judged || item.copy.is_some());
            item.is_some_and(|item| decisions.get(&item.path) != Some(&Choice::KeepOriginal))
        };
        Some(self.members.get(&judged)?.iter().copied().find(is_kept).unwrap_or(judged))
    }
}

/// The files each one is judged for, itself first; none for one alone.
fn members(judged: &[usize]) -> HashMap<usize, Vec<usize>> {
    let mut members = HashMap::<usize, Vec<usize>>::new();
    for (at, &first) in judged.iter().enumerate().filter(|(at, first)| at != *first) {
        members.entry(first).or_insert_with(|| vec![first]).push(at);
    }
    members
}

/// The file judged for the one at a place, through any others between.
fn judged_for(items: &[Item], places: &HashMap<&OsStr, usize>, at: usize) -> usize {
    let next = |at: &usize| match &items.get(*at)?.verdict {
        Verdict::Redundant { of } => places.get(of.as_os_str()).copied(),
        _ => None,
    };
    std::iter::successors(Some(at), next).take(LINKS).last().unwrap_or(at)
}

/// Whether the file is worth copying when the one judged is not. The same
/// photo in doubt again is as much in doubt, but its clip is not in the
/// library.
fn may_stand_in(item: &Item, judged: &Item) -> bool {
    judged.verdict == Verdict::Import
        || (judged.is_in_doubt() && is_clip_of(&item.path, &judged.path))
}

/// Whether of two files with the same picture or clip, the first is the clip
/// and the other the motion photo that holds it.
#[must_use]
pub fn is_clip_of(clip: &Path, photo: &Path) -> bool {
    kind_of(clip) == Some(MediaKind::Video) && kind_of(photo) == Some(MediaKind::Photo)
}

fn kind_of(path: &Path) -> Option<MediaKind> {
    MediaKind::from_extension(path.extension()?.to_str()?)
}
