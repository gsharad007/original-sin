//! The user's choices of what to copy.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Action, Choice, ContentHash, Facts, Judgement, Verdict};
use sin_engine::{Chosen, compared_with};

use super::query::{is_richer, is_same};
use super::{Findings, keep};
use crate::model::command::Cmd;
use crate::model::message::Msg;
use crate::model::{Bucket, Filter, Screen};

impl Findings {
    pub(super) fn chosen(self, msg: &Msg) -> Self {
        match msg {
            Msg::Decide(choice) => self.decide_selected(*choice),
            Msg::DecideAll(choice) => self.decide_all(*choice),
            Msg::DecideListed(choice) => self.decide_listed(*choice),
            Msg::LeaveOutEdited => self.leave_out_edited(),
            Msg::KeepAllSame => self.decide_those(is_same, Choice::KeepOriginal),
            _ => self.decide_those(is_richer, Choice::ImportTakeout),
        }
    }

    /// The findings, with their choices kept for when the same two are
    /// merged again.
    pub(super) fn kept(self) -> (Screen, Vec<Cmd>) {
        let choices = self.decisions.iter().filter_map(|(path, &choice)| self.made(path, choice));
        let kept = Cmd::KeepChoices { request: self.request.clone(), choices: choices.collect() };
        let (next, weigh) = self.weigh();
        (keep(next).0, std::iter::once(kept).chain(weigh).collect())
    }

    /// A choice made, with what it was made of.
    fn made(&self, path: &Path, choice: Choice) -> Option<Chosen> {
        let content = self.takeout_facts(path)?.content;
        let at = self.position(path)?;
        let judgement = self.scan.judgements.get(at)?;
        let original = self.original_of(at).and_then(|at| self.scan.takeout.get(at));
        let beside = compared_with(judgement).iter().filter_map(|other| self.held_as(other));
        let beside = beside.chain(original.map(|facts| facts.content));
        Some(Chosen { path: path.to_path_buf(), content, choice, beside: beside.collect() })
    }

    /// What the file at `path` holds, if the library has it or the import
    /// brings it: no other was left out for its sake.
    fn held_as(&self, path: &Path) -> Option<ContentHash> {
        let brought = || {
            let at = self.position(path).filter(|&at| self.is_coming(at))?;
            self.scan.takeout.get(at)
        };
        self.library_facts(path).or_else(brought).map(|facts| facts.content)
    }

    fn decide_selected(self, choice: Choice) -> Self {
        let picked = self.selected.clone().and_then(|path| Some((self.position(&path)?, path)));
        let Some((at, path)) = picked.filter(|(at, _)| self.plan.is_open(*at)) else { return self };
        let chosen = self.spread((at, choice), &|_| true);
        let next = self.with_choices(&chosen, choice);
        let selected = next.after(&path);
        Self { selected, ..next }
    }

    /// The files a choice for one is for. Leaving out a new photo leaves
    /// out its clip, and the copies of it that are meant too, or another
    /// would only take its place.
    pub(super) fn spread(
        &self,
        (at, choice): (usize, Choice),
        is_meant: &dyn Fn(usize) -> bool,
    ) -> Vec<usize> {
        let is_copied = matches!(self.actions.get(at), Some(Action::Copy(_)));
        if choice == Choice::ImportTakeout || !is_copied || self.is_in_doubt(at) {
            return vec![at];
        }
        let is_too =
            |other: &usize| *other == at || is_meant(*other) || self.is_clip_of(*other, at);
        self.plan.tied(at).into_iter().filter(is_too).collect()
    }

    fn is_in_doubt(&self, at: usize) -> bool {
        let judgement = self.scan.judgements.get(at);
        judgement.is_some_and(|judgement| matches!(judgement.verdict, Verdict::Review { .. }))
    }

    fn is_clip_of(&self, at: usize, photo: usize) -> bool {
        let is_photo = |at: usize| self.scan.takeout.get(at).is_some_and(Facts::is_photo);
        is_photo(photo) && !is_photo(at)
    }

    /// The file to choose for next: another in doubt, or in a list of all
    /// kinds the one below.
    fn after(&self, path: &Path) -> Option<PathBuf> {
        if self.filter == Filter::Only(Bucket::NeedsReview) {
            return self.next_pending(Some(path));
        }
        let at = self.position(path)?;
        let below = self.visible.iter().find(|&&index| index > at).copied().unwrap_or(at);
        self.scan.judgements.get(below).map(|judgement| judgement.takeout.clone())
    }

    fn decide_all(self, choice: Choice) -> Self {
        let pending: Vec<usize> = self.pending().map(|(at, _)| at).collect();
        Self { selected: None, ..self }.with_choices(&pending, choice)
    }

    /// Chooses for the files listed. A copy of one that the words find too,
    /// though a list of one kind does not show it, is left out with it.
    fn decide_listed(self, choice: Choice) -> Self {
        let is_found = self.shelves.words.holding(&self.narrow);
        let open = self.visible.iter().filter(|&&at| self.plan.is_open(at));
        let chosen: Vec<usize> =
            open.flat_map(|&at| self.spread((at, choice), &is_found)).collect();
        drop(is_found);
        self.with_choices(&chosen, choice)
    }

    pub(super) fn with_choices(mut self, files: &[usize], choice: Choice) -> Self {
        let rejected = self.rejected_for_better();
        for judged in files.iter().filter_map(|&at| self.scan.judgements.get(at)) {
            self.decisions.insert(judged.takeout.clone(), choice);
            self.shelves.for_original.remove(&judged.takeout);
        }
        let tied = files.iter().flat_map(|&at| self.plan.tied(at)).collect();
        let files = files.iter().copied().collect();
        self.acting(tied).asking_again(&rejected, &files).following_originals().counted()
    }

    /// The findings, with what is to be done with these files anew.
    pub(super) fn acting(mut self, files: BTreeSet<usize>) -> Self {
        let actions = Arc::make_mut(&mut self.actions);
        for at in files {
            let new = self.plan.action(at, &self.decisions);
            actions.get_mut(at).zip(new).into_iter().for_each(|(old, new)| *old = new);
        }
        self
    }

    /// Chooses for the files in doubt that are of one kind.
    fn decide_those(self, are: fn(&Judgement) -> bool, choice: Choice) -> Self {
        let those = self.pending().filter(|(_, judgement)| are(judgement));
        let those: Vec<usize> = those.map(|(at, _)| at).collect();
        let next = self.with_choices(&those, choice);
        let selected = next.next_pending(None);
        Self { selected, ..next }
    }
}
