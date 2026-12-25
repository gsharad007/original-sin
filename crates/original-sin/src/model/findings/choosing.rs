//! The user's choices of what to copy.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Choice, Judgement, Verdict};
use sin_engine::Chosen;

use super::query::is_richer;
use super::{Findings, keep};
use crate::model::command::Cmd;
use crate::model::message::Msg;
use crate::model::{Bucket, Filter, Screen};

/// Whether there is anything to choose: a file the library holds already,
/// or one that another stands for, is never copied.
const fn is_open(judgement: &Judgement) -> bool {
    matches!(judgement.verdict, Verdict::Import | Verdict::Review { .. })
}

impl Findings {
    pub(super) fn chosen(self, msg: &Msg) -> Self {
        match msg {
            Msg::Decide(choice) => self.decide_selected(*choice),
            Msg::DecideAll(choice) => self.decide_all(*choice),
            Msg::DecideListed(choice) => self.decide_listed(*choice),
            _ => self.import_all_richer(),
        }
    }

    /// The findings, with their choices kept for when the same two are
    /// merged again.
    pub(super) fn kept(self) -> (Screen, Vec<Cmd>) {
        let holds = |path: &Path| self.takeout_facts(path).map(|facts| facts.content);
        let choices = self.decisions.iter().filter_map(|(path, &choice)| {
            Some(Chosen { path: path.clone(), content: holds(path)?, choice })
        });
        let kept = Cmd::KeepChoices { request: self.request.clone(), choices: choices.collect() };
        let (next, weigh) = self.weigh();
        (keep(next).0, std::iter::once(kept).chain(weigh).collect())
    }

    fn decide_selected(self, choice: Choice) -> Self {
        let picked = self.selected.as_deref().and_then(|path| self.position(path));
        let open = picked.and_then(|at| self.scan.judgements.get(at)).filter(|j| is_open(j));
        let Some(path) = open.map(|judgement| judgement.takeout.clone()) else { return self };
        let next = self.with_choices(vec![path.clone()], choice);
        let selected = next.after(&path);
        Self { selected, ..next }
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
        let pending = self.pending().map(|judgement| judgement.takeout.clone()).collect();
        Self { selected: None, ..self }.with_choices(pending, choice)
    }

    fn decide_listed(self, choice: Choice) -> Self {
        let listed = self.open_listed().map(|judgement| judgement.takeout.clone()).collect();
        self.with_choices(listed, choice)
    }

    /// The files listed that the user can choose for.
    fn open_listed(&self) -> impl Iterator<Item = &Judgement> {
        let listed = self.visible.iter().filter_map(|&at| self.scan.judgements.get(at));
        listed.filter(|judgement| is_open(judgement))
    }

    fn with_choices(mut self, files: Vec<PathBuf>, choice: Choice) -> Self {
        for file in files {
            self.decide(file, choice);
        }
        self.counted()
    }

    fn decide(&mut self, file: PathBuf, choice: Choice) {
        let at = self.position(&file);
        self.decisions.insert(file, choice);
        let actions = Arc::make_mut(&mut self.actions);
        let action = at.and_then(|at| actions.get_mut(at).zip(self.plan.action(at, Some(choice))));
        if let Some((old, new)) = action {
            *old = new;
        }
    }

    fn import_all_richer(self) -> Self {
        let richer = self.pending().filter(|judgement| is_richer(judgement));
        let richer = richer.map(|judgement| judgement.takeout.clone()).collect();
        let next = self.with_choices(richer, Choice::ImportTakeout);
        let selected = next.next_pending(None);
        Self { selected, ..next }
    }
}
