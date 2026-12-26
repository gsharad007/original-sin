//! One judged file, and what becomes of it by itself.

use std::path::{Path, PathBuf};

use super::{Action, Choice, CopyJob, SkipReason};
use crate::verdict::{Doubt, Judgement, Verdict};

/// A judged file, with the copy to make of it if one is wanted.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub path: PathBuf,
    pub verdict: Verdict,
    pub copy: Option<CopyJob>,
}

impl Item {
    pub(super) fn of(judgement: Judgement) -> Self {
        Self { path: judgement.takeout, verdict: judgement.verdict, copy: None }
    }

    pub(super) const fn is_in_doubt(&self) -> bool {
        matches!(self.verdict, Verdict::Review { .. })
    }

    pub(super) fn action(&self, choice: Option<Choice>) -> Action {
        let skip = |why| Action::Skip { path: self.path.clone(), why };
        match (&self.verdict, choice) {
            (Verdict::Covered { by, tier }, _) => {
                skip(SkipReason::Covered { by: by.clone(), tier: *tier })
            }
            (Verdict::Redundant { of }, _) => skip(SkipReason::Redundant { of: of.clone() }),
            (Verdict::Import, Some(Choice::KeepOriginal)) => skip(SkipReason::LeftOut),
            (Verdict::Review { .. }, Some(Choice::KeepOriginal)) => skip(SkipReason::KeptOriginal),
            (Verdict::Review { doubt, candidates }, None) => {
                self.undecided(*doubt, candidates.clone())
            }
            _ => self.copy.clone().map_or_else(|| skip(SkipReason::LeftOut), Action::Copy),
        }
    }

    fn undecided(&self, doubt: Doubt, candidates: Vec<PathBuf>) -> Action {
        Action::Decide { path: self.path.clone(), doubt, candidates }
    }

    /// Leaves it out, as another file of the Takeout is as good.
    pub(super) fn stood_for(&self, by: &Path) -> Action {
        let why = SkipReason::Redundant { of: by.to_path_buf() };
        Action::Skip { path: self.path.clone(), why }
    }
}
