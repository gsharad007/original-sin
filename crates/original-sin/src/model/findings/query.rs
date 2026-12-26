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
        self.shelves.takeout.find(&self.scan.takeout, path)
    }

    /// What the scan read of the library file at `path`.
    #[must_use]
    pub fn library_facts(&self, path: &Path) -> Option<&Facts> {
        self.shelves.library.find(&self.scan.library, path)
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

    /// The next file listed that is in doubt after `after`, round to the
    /// start; the first when none is given.
    #[must_use]
    pub fn next_pending(&self, after: Option<&Path>) -> Option<PathBuf> {
        let after = after.and_then(|path| self.position(path));
        let start = after.map_or(0, |after| self.visible.partition_point(|&at| at <= after));
        let (before, below) = self.visible.split_at_checked(start)?;
        let is_open = |at: &&usize| matches!(self.actions.get(**at), Some(Action::Decide { .. }));
        let next = below.iter().chain(before).find(is_open)?;
        self.scan.judgements.get(*next).map(|judgement| judgement.takeout.clone())
    }

    /// Where the Takeout file at `path` is among the judgements, which are
    /// in the order the files were read in.
    #[must_use]
    pub fn position(&self, path: &Path) -> Option<usize> {
        self.shelves.takeout.place(&self.scan.takeout, path)
    }

    /// The file listed just after the one picked, or just before it; the
    /// first when none listed is picked.
    #[must_use]
    pub fn neighbour(&self, after: bool) -> Option<PathBuf> {
        let picked = self.selected.as_deref().and_then(|path| self.row_of(path));
        let row = picked.map_or(0, |row| if after { row + 1 } else { row.saturating_sub(1) });
        let row = row.min(self.visible.len().checked_sub(1)?);
        let judgement = self.scan.judgements.get(*self.visible.get(row)?)?;
        Some(judgement.takeout.clone())
    }

    /// Whether the file at `path` is the one picked.
    #[must_use]
    pub fn is_picked(&self, path: &Path) -> bool {
        self.selected.as_deref() == Some(path)
    }

    /// Which row of the list shows the file at `path`.
    #[must_use]
    pub fn row_of(&self, path: &Path) -> Option<usize> {
        self.visible.binary_search(&self.position(path)?).ok()
    }

    /// The better version in the Takeout of the file at `path`, if that is
    /// why it is in doubt.
    #[must_use]
    pub fn better_than(&self, path: &Path) -> Option<PathBuf> {
        match &self.scan.judgements.get(self.position(path)?)?.verdict {
            Verdict::Review { doubt: Doubt::Poorer, candidates } => candidates.first().cloned(),
            _ => None,
        }
    }

    /// How many files in doubt are better copies of a library photo.
    #[must_use]
    pub fn richer_pending(&self) -> usize {
        self.pending().filter(|(_, judgement)| is_richer(judgement)).count()
    }

    /// The judgements still for the user to decide, and where each is.
    pub(super) fn pending(&self) -> impl Iterator<Item = (usize, &Judgement)> {
        let both = self.scan.judgements.iter().zip(self.actions.iter()).enumerate();
        both.filter(|(_, (_, action))| matches!(action, Action::Decide { .. }))
            .map(|(at, (judgement, _))| (at, judgement))
    }
}

/// Whether the file in doubt is a better copy of a library photo.
pub(super) const fn is_richer(judgement: &Judgement) -> bool {
    matches!(judgement.verdict, Verdict::Review { doubt: Doubt::Richer, .. })
}
