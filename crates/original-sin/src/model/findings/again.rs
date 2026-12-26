//! Asking again about a file left out for a better version of it, once that
//! version is left out as well: of the two, one is wanted.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sin_core::{Action, Choice, Doubt, Judgement, Verdict};

use super::Findings;

/// A file left out, and the better version it was left out for, by their
/// places among the judgements.
type Rejected = (usize, usize);

impl Findings {
    /// The files left out for a better version that is still to come.
    pub(super) fn rejected_for_better(&self) -> Vec<Rejected> {
        let judgements = self.scan.judgements.iter().enumerate();
        let both = |(at, judged)| Some((at, self.position(self.rejected_for(judged)?)?));
        judgements.filter_map(both).filter(|&(_, better)| self.is_coming(better)).collect()
    }

    /// The better version the file was left out for, if it was.
    fn rejected_for<'a>(&self, judged: &'a Judgement) -> Option<&'a PathBuf> {
        let is_out = || self.decisions.get(&judged.takeout) == Some(&Choice::KeepOriginal);
        match &judged.verdict {
            Verdict::Review { doubt: Doubt::Poorer, candidates } if is_out() => candidates.first(),
            _ => None,
        }
    }

    /// Whether the import brings the file, a copy of it, or may yet.
    pub(super) fn is_coming(&self, at: usize) -> bool {
        self.is_any(at, |action| matches!(action, Action::Copy(_) | Action::Decide { .. }))
    }

    /// Whether this is done with the file, or with one that is as good.
    pub(super) fn is_any(&self, at: usize, is_so: impl Fn(&Action) -> bool) -> bool {
        self.plan.tied(at).into_iter().any(|at| self.actions.get(at).is_some_and(&is_so))
    }

    /// Asks again about each of the `rejected` whose better version no
    /// longer comes, but for the files just chosen for.
    pub(super) fn asking_again(mut self, rejected: &[Rejected], chosen: &BTreeSet<usize>) -> Self {
        let is_lost = |&&(at, better): &&Rejected| !chosen.contains(&at) && !self.is_coming(better);
        let lost: Vec<usize> = rejected.iter().filter(is_lost).map(|&(at, _)| at).collect();
        for path in lost.iter().filter_map(|&at| self.scan.judgements.get(at)) {
            self.decisions.remove(&path.takeout);
        }
        let tied = lost.iter().flat_map(|&at| self.plan.tied(at)).collect();
        self.acting(tied)
    }
}
