use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::layout::Layout;
use crate::moment::{LocalSecond, UtcSecond};
use crate::place::Place;
use crate::verdict::{Doubt, Judgement, Tier, Verdict};

mod names;

use names::{Naming, name_key};

/// What the user chose for a file in doubt, or for a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Skip the Takeout file: the library's photo is kept, or the new one
    /// left out.
    KeepOriginal,
    /// Copy the Takeout file into the library.
    ImportTakeout,
}

/// The user's choice for each Takeout file it was made for, by its path.
pub type Decisions = BTreeMap<PathBuf, Choice>;

/// A file to copy from the Takeout into the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyJob {
    /// Where the file is, within the Takeout.
    pub from: PathBuf,
    /// Where the copy goes, within the library.
    pub to: PathBuf,
    /// The time to set as the copy's last change.
    pub stamp: Option<UtcSecond>,
    /// When the Takeout says it was taken, to keep beside the copy.
    pub taken: Option<UtcSecond>,
    /// When it was taken, by the clock its folder is named by.
    pub clock: Option<LocalSecond>,
    /// The hash the file must have.
    pub content: ContentHash,
    /// How many bytes the file holds.
    pub bytes: u64,
    /// Where the Takeout says it was taken, to keep beside the copy.
    pub place: Option<Place>,
    /// The caption the Takeout gives it, to keep beside the copy.
    pub caption: Option<String>,
}

/// Why a Takeout file is not copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The library already holds it.
    Covered {
        /// The library photo that holds it.
        by: PathBuf,
        /// How surely.
        tier: Tier,
    },
    /// Another Takeout file has the same bytes and stands for it.
    Redundant {
        /// The Takeout file that stands for it.
        of: PathBuf,
    },
    /// The user chose the library's photo.
    KeptOriginal,
    /// It is new, and the user left it out.
    LeftOut,
}

/// What to do with one Takeout file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Action {
    /// Copy it into the library.
    Copy(CopyJob),
    /// Leave it out.
    Skip {
        /// Where the file is, within the Takeout.
        path: PathBuf,
        /// Why it is left out.
        why: SkipReason,
    },
    /// Ask the user, who has not chosen yet.
    Decide {
        /// Where the file is, within the Takeout.
        path: PathBuf,
        /// Why it is in doubt.
        doubt: Doubt,
        /// The library photos it may be.
        candidates: Vec<PathBuf>,
    },
}

/// The copies, skips and questions that follow from a scan.
#[derive(Clone, Debug)]
pub struct Plan(Vec<Item>);

/// A judged file, with the copy to make of it if one is wanted.
#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    verdict: Verdict,
    copy: Option<CopyJob>,
}

impl Plan {
    /// The plan for the judged Takeout files, filing copies in `layout` and
    /// naming none like a library file.
    ///
    /// Each file that may be copied has its name from the start, so that no
    /// choice for one changes the name of another; new files are named
    /// before those in doubt.
    #[must_use]
    pub fn new(
        library: &[Facts],
        takeout: &[Facts],
        judgements: Vec<Judgement>,
        layout: Layout,
    ) -> Self {
        let taken = library.iter().map(|facts| name_key(facts.path())).collect();
        let mut naming = Naming { layout, taken };
        let facts = takeout.iter().map(|facts| (facts.path.as_os_str(), facts)).collect();
        let mut items: Vec<Item> = judgements.into_iter().map(Item::of).collect();
        naming.name(items.iter_mut().filter(|item| item.verdict == Verdict::Import), &facts);
        naming.name(items.iter_mut().filter(|item| item.is_in_doubt()), &facts);
        Self(items)
    }

    /// What to do with each judged file, given the user's choices: a file in
    /// doubt is copied or skipped as chosen, or left to decide. Copies get
    /// names no other file in their folder has.
    #[must_use]
    pub fn actions(&self, decisions: &Decisions) -> Vec<Action> {
        self.0.iter().map(|item| item.action(decisions.get(&item.path).copied())).collect()
    }

    /// What to do with the judged file at a place, given the user's choice
    /// for it.
    #[must_use]
    pub fn action(&self, at: usize, choice: Option<Choice>) -> Option<Action> {
        Some(self.0.get(at)?.action(choice))
    }
}

impl Item {
    fn of(judgement: Judgement) -> Self {
        Self { path: judgement.takeout, verdict: judgement.verdict, copy: None }
    }

    const fn is_in_doubt(&self) -> bool {
        matches!(self.verdict, Verdict::Review { .. })
    }

    fn action(&self, choice: Option<Choice>) -> Action {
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
}

#[cfg(test)]
mod tests;
