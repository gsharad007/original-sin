use std::path::{Path, PathBuf};

use sin_core::{Action, CopyJob, Doubt, Facts, Judgement, Verdict};

use super::Findings;

impl Findings {
    /// The judgement of the finding at `index` and what is to be done with it.
    #[must_use]
    pub fn row(&self, index: usize) -> Option<(&Judgement, &Action)> {
        Some((self.scan.judgements.get(index)?, self.actions.get(index)?))
    }

    /// What the scan read of the Takeout file at `path`.
    #[must_use]
    pub fn takeout_facts(&self, path: &Path) -> Option<&Facts> {
        self.scan.takeout.iter().find(|facts| facts.path() == path)
    }

    /// What the scan read of the library file at `path`.
    #[must_use]
    pub fn library_facts(&self, path: &Path) -> Option<&Facts> {
        self.scan.library.iter().find(|facts| facts.path() == path)
    }

    /// The copies to make.
    #[must_use]
    pub fn jobs(&self) -> Vec<CopyJob> {
        self.actions
            .iter()
            .filter_map(
                |action| if let Action::Copy(job) = action { Some(job.clone()) } else { None },
            )
            .collect()
    }

    /// The next file in doubt after `after`, round to the start; the first
    /// when none is given.
    #[must_use]
    pub fn next_pending(&self, after: Option<&Path>) -> Option<PathBuf> {
        let count = self.actions.len();
        let start = after.and_then(|path| self.position(path)).map_or(0, |index| index + 1);
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|&index| matches!(self.actions.get(index), Some(Action::Decide { .. })))
            .and_then(|index| self.scan.judgements.get(index))
            .map(|judgement| judgement.takeout.clone())
    }

    fn position(&self, path: &Path) -> Option<usize> {
        self.scan.judgements.iter().position(|judgement| judgement.takeout == path)
    }

    /// How many files in doubt are better copies of a library photo.
    #[must_use]
    pub fn richer_pending(&self) -> usize {
        self.pending_paths().filter(|path| self.is_richer(path)).count()
    }

    pub(super) fn is_richer(&self, path: &Path) -> bool {
        self.scan.judgements.iter().any(|j| {
            j.takeout == path && matches!(j.verdict, Verdict::Review { doubt: Doubt::Richer, .. })
        })
    }

    pub(super) fn pending_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.actions.iter().filter_map(|action| match action {
            Action::Decide { path, .. } => Some(path.clone()),
            _ => None,
        })
    }
}
