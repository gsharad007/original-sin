//! Sort through: one photo at a time, kept, binned or made a favourite,
//! moving on after each, with the space the binned photos would free.
//!
//! Kept photos are picked and binned ones rejected, so sorting again later
//! starts where it left off, with the photos neither picked nor rejected.
//! Nothing leaves the disk until the trash is asked for at the end, and
//! that asks first.

use std::collections::BTreeSet;

use sin_catalog::{Catalog, Collection, Edit, Entry, Flag};

use super::history::Step;
use super::{Cmd, Library, browse, organise, viewer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Keep,
    Bin,
    Favourite,
}

impl Choice {
    fn edits(self) -> Vec<Edit> {
        match self {
            Self::Keep => vec![Edit::Flag(Flag::Picked)],
            Self::Bin => vec![Edit::Flag(Flag::Rejected)],
            Self::Favourite => vec![Edit::Flag(Flag::Picked), Edit::Favorite(true)],
        }
    }
}

/// A photo sorted: what was chosen, and the flag and favourite of each
/// file of its stack before, to go back to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sorted {
    choice: Choice,
    before: Vec<(usize, Flag, bool)>,
}

impl Sorted {
    fn follow(&self, place: impl Fn(usize) -> Option<usize>) -> Self {
        let before = self.before.iter().filter_map(|&(at, flag, on)| Some((place(at)?, flag, on)));
        Self { choice: self.choice, before: before.collect() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sorting {
    /// The photos to sort, in the order they were shown.
    pub photos: Vec<usize>,
    /// What was chosen for each photo sorted so far, in order.
    sorted: Vec<Sorted>,
}

impl Sorting {
    /// The photo to sort next, if any are left.
    #[must_use]
    pub fn next(&self) -> Option<usize> {
        self.photos.get(self.sorted.len()).copied()
    }

    /// How many photos have been sorted.
    #[must_use]
    pub const fn done(&self) -> usize {
        self.sorted.len()
    }

    /// How many photos were given this choice.
    #[must_use]
    pub fn count(&self, choice: Choice) -> usize {
        self.sorted.iter().filter(|sorted| sorted.choice == choice).count()
    }

    /// The same photos and choices at their new places, without the photos
    /// that have none; nothing if none are left.
    fn follow(&self, place: impl Fn(usize) -> Option<usize>) -> Option<Self> {
        let choices = self.sorted.iter().map(Some).chain(std::iter::repeat(None));
        let there = self.photos.iter().zip(choices).filter_map(|(&at, s)| Some((place(at)?, s)));
        let (photos, sorted): (Vec<usize>, Vec<Option<&Sorted>>) = there.unzip();
        let sorted = sorted.into_iter().flatten().map(|sorted| sorted.follow(&place)).collect();
        (!photos.is_empty()).then_some(Self { photos, sorted })
    }

    /// The photos binned, in the order they were sorted.
    fn binned(&self) -> impl Iterator<Item = usize> + '_ {
        let sorted = self.photos.iter().zip(&self.sorted);
        sorted.filter(|(_, sorted)| sorted.choice == Choice::Bin).map(|(&at, _)| at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Sort the chosen photos, or else every photo shown, that are neither
    /// picked nor rejected yet.
    Start,
    Choose(Choice),
    /// Go back to the photo before, as it was.
    Back,
    /// Stop, to see what was sorted.
    Stop,
    /// Go on sorting after stopping.
    Resume,
    /// Ask to move the photos binned, and still rejected, to the trash.
    Trash,
    /// Show every rejected photo.
    ShowBinned,
    /// Put away what was sorted.
    Close,
}

impl Library {
    pub(super) fn sort_through(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Start => self.no_command(Self::start_sorting),
            Msg::Choose(choice) => self.choose(choice),
            Msg::Back => self.sort_back(),
            Msg::Stop => self.no_command(|library| library.view(viewer::Msg::Close)),
            Msg::Resume => self.no_command(Self::sort_on),
            Msg::Trash => self.trash_binned(),
            Msg::ShowBinned => self.no_command(|library| {
                library.sorting = None;
                library.browse(browse::Msg::Show(Collection::Rejected));
            }),
            Msg::Close => self.no_command(|library| library.sorting = None),
        }
    }

    fn start_sorting(&mut self) {
        let chosen = |at: &usize| self.selected.len() < 2 || self.selected.contains(at);
        let unsorted = |at: &usize| self.catalog.get(*at).is_some_and(unsorted);
        let photos: Vec<usize> =
            self.shown.iter().copied().filter(chosen).filter(unsorted).collect();
        let Some(&first) = photos.first() else {
            self.notice = Some(
                "Every photo here is picked or rejected already. Unflag photos (U) to sort \
                    them again."
                    .to_owned(),
            );
            return;
        };
        self.sorting = Some(Sorting { photos, sorted: Vec::new() });
        self.view(viewer::Msg::Open(first));
    }

    fn choose(&mut self, choice: Choice) -> Vec<Cmd> {
        let Some(at) = self.sorting.as_ref().and_then(Sorting::next) else { return Vec::new() };
        let stack = self.with_partners(vec![at], false);
        let entries = stack.iter().filter_map(|&at| Some((at, self.catalog.get(at)?)));
        let before = entries.map(|(at, e)| (at, e.meta.flag, e.meta.favorite)).collect();
        let mut changed = Vec::new();
        for edit in choice.edits() {
            changed.extend(self.catalog.apply(&stack, &edit));
        }
        if let Some(sorting) = &mut self.sorting {
            sorting.sorted.push(Sorted { choice, before });
        }
        self.sort_on();
        self.remember(Step::metas(changed))
    }

    /// Puts the photo sorted last back as it was, and shows it again.
    fn sort_back(&mut self) -> Vec<Cmd> {
        let Some(sorted) = self.sorting.as_mut().and_then(|s| s.sorted.pop()) else {
            return Vec::new();
        };
        let mut changed = Vec::new();
        for (at, flag, favorite) in sorted.before {
            changed.extend(self.catalog.apply(&[at], &Edit::Flag(flag)));
            changed.extend(self.catalog.apply(&[at], &Edit::Favorite(favorite)));
        }
        self.sort_on();
        self.remember(Step::metas(changed))
    }

    /// Shows the next photo to sort, or what was sorted once none are left.
    fn sort_on(&mut self) {
        let Some(next) = self.sorting.as_ref().map(Sorting::next) else { return };
        match next {
            Some(next) if self.viewer.is_some() => self.jump(Some(next)),
            Some(next) => self.view(viewer::Msg::Open(next)),
            None => self.view(viewer::Msg::Close),
        }
    }

    /// What is being sorted, as it is found in `read`.
    pub(super) fn sorting_in(&self, read: &Catalog) -> Option<Sorting> {
        let place = |at: usize| {
            let here = self.catalog.get(at)?;
            read.find_copy(here.path(), here.copy)
        };
        self.sorting.as_ref().and_then(|sorting| sorting.follow(place))
    }

    /// Goes on with the next photo to sort if the one in the viewer is gone.
    pub(super) fn sort_again(&mut self, was_viewing: bool) {
        if was_viewing && self.viewer.is_none() {
            self.sort_on();
        }
    }

    /// The photos binned while sorting that are still rejected.
    fn still_binned(&self) -> Vec<usize> {
        let Some(sorting) = &self.sorting else { return Vec::new() };
        let rejected =
            |at: &usize| self.catalog.get(*at).is_some_and(|e| e.meta.flag == Flag::Rejected);
        sorting.binned().filter(rejected).collect()
    }

    /// How many bytes moving the binned photos to the trash would free,
    /// counting the files stacked with them.
    pub fn sorting_frees(&self) -> u64 {
        let files = self.with_partners(self.still_binned(), false);
        let entries = files.iter().filter_map(|&at| self.catalog.get(at));
        entries.filter(|entry| !entry.is_copy()).map(|entry| entry.facts.bytes).sum()
    }

    /// How many photos binned while sorting are still rejected.
    pub fn sorting_binned(&self) -> usize {
        self.still_binned().len()
    }

    /// Chooses the binned photos and asks to move them to the trash.
    fn trash_binned(&mut self) -> Vec<Cmd> {
        let binned = self.still_binned();
        self.sorting = None;
        let Some(&first) = binned.first() else { return Vec::new() };
        self.viewer = None;
        self.selected = binned.into_iter().collect::<BTreeSet<usize>>();
        self.focus = Some(first);
        self.anchor = Some(first);
        self.organise(organise::Msg::Trash)
    }
}

/// Whether an entry would be sorted: a file of its own, neither picked
/// nor rejected.
fn unsorted(entry: &Entry) -> bool {
    !entry.is_copy() && entry.meta.flag == Flag::Unflagged
}

#[cfg(test)]
mod tests;
