//! Copies and look-alikes: which photos are shown together, and what each
//! is to the best of them.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

mod judge;

pub(crate) use judge::{Judge, shutter};

/// What a photo is to a better one shown with it, the surest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kin {
    /// Its file holds the same bytes.
    Same,
    /// Its file holds the same picture, with other details.
    Details,
    /// The same shot with fewer pixels.
    Smaller,
    /// The same shot and size, saved again.
    Resaved,
    /// The same shot, changed or cropped.
    Edited,
    /// A picture that looks like it.
    Alike,
    /// The same scene shot again.
    Again,
}

impl Kin {
    /// Whether nothing of the picture is lost without it.
    #[must_use]
    pub const fn is_spare(self) -> bool {
        matches!(self, Self::Same | Self::Details)
    }
}

/// Photos shown together, in groups.
#[derive(Clone, Debug, Default)]
pub struct Copies {
    /// Each group, its best photo first.
    pub groups: Vec<Vec<usize>>,
    /// What each photo but the best of its group is, and to which better
    /// one.
    pub kin: HashMap<usize, (Kin, usize)>,
}

impl Copies {
    /// The best photo of each group.
    #[must_use]
    pub fn best(&self) -> BTreeSet<usize> {
        self.groups.iter().filter_map(|group| group.first().copied()).collect()
    }

    /// What the photos of a group are to its best at the least.
    #[must_use]
    pub fn least(&self, group: &[usize]) -> Option<Kin> {
        group.iter().filter_map(|at| self.kin.get(at)).map(|(kin, _)| *kin).max()
    }
}

impl Copies {
    /// The groups as `moved` says where each photo is now, and apart from
    /// them those some of whose photos are gone, as they are left.
    pub(crate) fn moved(self, moved: impl Fn(usize) -> Option<usize>) -> (Self, Vec<Vec<usize>>) {
        let left = |group: &Vec<usize>| group.iter().filter_map(|&at| moved(at)).collect();
        let is_whole = |group: &Vec<usize>| group.iter().all(|&at| moved(at).is_some());
        let (whole, broken): (Vec<_>, Vec<_>) = self.groups.iter().partition(|g| is_whole(g));
        let apart: HashSet<usize> = broken.iter().copied().flatten().copied().collect();
        let kin = self.kin.into_iter().filter(|(at, _)| !apart.contains(at));
        let kin = kin.filter_map(|(at, (kin, better))| Some((moved(at)?, (kin, moved(better)?))));
        let whole = whole.into_iter().map(left).collect();
        (Self { groups: whole, kin: kin.collect() }, broken.into_iter().map(left).collect())
    }

    /// These groups and those, the surest copies first.
    pub(crate) fn with(mut self, more: Self) -> Self {
        self.kin.extend(more.kin);
        self.groups.extend(more.groups);
        let mut groups = std::mem::take(&mut self.groups);
        groups.sort_by_cached_key(|group| (self.least(group), group.iter().min().copied()));
        Self { groups, kin: self.kin }
    }
}

/// Whether the file is of a kind whose picture can be told from what is
/// said of it.
pub(crate) fn has_picture_hash(path: &Path) -> bool {
    let extension = path.extension().map(|kind| kind.to_string_lossy().to_lowercase());
    extension.is_some_and(|kind| ["jpg", "jpeg", "png"].contains(&kind.as_str()))
}

#[cfg(test)]
mod tests;
