use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::layout::Layout;
use crate::moment::{LocalSecond, UtcSecond};
use crate::place::Place;
use crate::verdict::{Doubt, Judgement, Verdict};

mod days;
mod groups;
mod item;
mod names;
mod portable;

use days::Days;
use groups::Groups;
pub use groups::is_clip_of;
use item::Item;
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
    /// When the Takeout says it was taken, if only by the file's name, to
    /// keep beside the copy.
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
    /// The library already holds the same bytes.
    Covered {
        /// The library photo that holds it.
        by: PathBuf,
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
pub struct Plan {
    items: Vec<Item>,
    groups: Groups,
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
        let mut naming = Naming { layout, days: Days::of(library), taken };
        let facts = takeout.iter().map(|facts| (facts.path.as_os_str(), facts)).collect();
        let mut items: Vec<Item> = judgements.into_iter().map(Item::of).collect();
        naming.name(items.iter_mut().filter(|item| item.verdict == Verdict::Import), &facts);
        naming.name(items.iter_mut().filter(|item| item.is_in_doubt()), &facts);
        let groups = Groups::of(&items);
        for pair in groups.stand_ins(&items) {
            naming.name_stand_in((&mut items, &facts), pair);
        }
        Self { items, groups }
    }

    /// What to do with each judged file, given the user's choices: a file in
    /// doubt is copied or skipped as chosen, or left to decide. Copies get
    /// names no other file in their folder has.
    #[must_use]
    pub fn actions(&self, decisions: &Decisions) -> Vec<Action> {
        (0..self.items.len()).filter_map(|at| self.action(at, decisions)).collect()
    }

    /// What to do with the judged file at a place, given the user's choices.
    #[must_use]
    pub fn action(&self, at: usize, decisions: &Decisions) -> Option<Action> {
        let item = self.items.get(at)?;
        let choice = decisions.get(&item.path).copied();
        match self.groups.instead((&self.items, decisions), at) {
            None => Some(item.action(choice)),
            Some(instead) if instead == at => item.copy.clone().map(Action::Copy),
            Some(instead) => Some(item.stood_for(&self.items.get(instead)?.path)),
        }
    }

    /// The files that a choice for the one at a place may tell on: itself,
    /// those with the same bytes, and the clips it holds.
    #[must_use]
    pub fn tied(&self, at: usize) -> Vec<usize> {
        self.groups.tied(at)
    }

    /// Whether the user can choose for the file at a place: one the library
    /// holds, or one that is a photo in doubt over again, is never copied.
    #[must_use]
    pub fn is_open(&self, at: usize) -> bool {
        self.items.get(at).is_some_and(|item| item.copy.is_some())
    }
}

#[cfg(test)]
mod tests;
