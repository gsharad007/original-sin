//! Leaving out the versions Google Photos edited where the original is there
//! too, for who wants only originals.

use std::path::PathBuf;

use sin_core::{Action, Choice, SkipReason};
use sin_engine::Kept;

use super::Findings;
use super::shelf::Shelves;

impl Findings {
    /// The edited versions that would come though their original does too, or
    /// is in the library.
    pub(super) fn needless(&self) -> Vec<usize> {
        let edited = self.shelves.edited.iter();
        let needless = edited.filter(|&(at, originals)| {
            self.plan.is_open(at) && self.is_coming(at) && self.held_of(originals).is_some()
        });
        needless.map(|(at, _)| at).collect()
    }

    /// The first of these that comes, or is in the library.
    fn held_of(&self, originals: &[usize]) -> Option<usize> {
        originals.iter().copied().find(|&at| self.is_held(at))
    }

    fn is_held(&self, at: usize) -> bool {
        self.is_any(at, |action| {
            let is_there = |why: &SkipReason| matches!(why, SkipReason::Covered { .. });
            matches!(action, Action::Copy(_))
                || matches!(action, Action::Skip { why, .. } if is_there(why))
        })
    }

    pub(super) fn leave_out_edited(self) -> Self {
        let edited = self.needless();
        let mut next = self.with_choices(&edited, Choice::KeepOriginal);
        let paths: Vec<PathBuf> = edited.iter().filter_map(|&at| next.path_of(at)).collect();
        next.shelves.for_original.extend(paths);
        next
    }

    /// The original for whose sake the edited version at `at` was left out.
    pub(super) fn original_of(&self, at: usize) -> Option<usize> {
        self.shelves.for_original.contains(&self.path_of(at)?).then_some(())?;
        self.held_of(self.shelves.edited.originals_of(at))
    }

    /// Takes up the choices kept from before.
    pub(super) fn taking_up(self, kept: Kept) -> Self {
        let shelves = Shelves { for_original: kept.for_original, ..self.shelves };
        Self { decisions: kept.decisions, shelves, ..self }
            .refreshed()
            .following_originals()
            .counted()
    }

    /// Has the edited versions left out for their original come after all
    /// where it no longer does: of the two, one is wanted.
    pub(super) fn following_originals(mut self) -> Self {
        let alone = self.left_alone();
        for judged in alone.iter().filter_map(|&at| self.scan.judgements.get(at)) {
            self.shelves.for_original.remove(&judged.takeout);
            self.decisions.remove(&judged.takeout);
        }
        let tied = alone.iter().flat_map(|&at| self.plan.tied(at)).collect();
        self.acting(tied)
    }

    /// The edited versions left out for an original that no longer comes.
    fn left_alone(&self) -> Vec<usize> {
        let is_left =
            |at| self.path_of(at).is_some_and(|path| self.shelves.for_original.contains(&path));
        let edited = self.shelves.edited.iter().filter(|(at, _)| is_left(*at));
        edited.filter(|(_, of)| self.held_of(of).is_none()).map(|(at, _)| at).collect()
    }

    fn path_of(&self, at: usize) -> Option<PathBuf> {
        Some(self.scan.judgements.get(at)?.takeout.clone())
    }
}
