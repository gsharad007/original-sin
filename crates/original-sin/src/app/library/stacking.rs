//! Files kept as one photo: a RAW+JPEG pair, or a Live Photo and its
//! video. Stars, tags, places, dates and moves reach the whole stack;
//! edits to the picture reach only the file they were made on.

use super::Library;

impl Library {
    /// The photos with the files stacked with them, unless stacks are
    /// shown apart. `photos_only` leaves out Live Photos' videos.
    pub fn with_partners(&self, photos: Vec<usize>, photos_only: bool) -> Vec<usize> {
        if self.separate_pairs || self.catalog.stacks().is_empty() {
            return photos;
        }
        let stacks = self.catalog.stacks();
        let asked: std::collections::HashSet<usize> = photos.iter().copied().collect();
        let wanted = |at: &usize| {
            !photos_only || self.catalog.get(*at).is_some_and(|entry| !entry.is_video())
        };
        let mut all: Vec<usize> = photos
            .iter()
            .flat_map(|&at| stacks.members(at))
            .filter(|at| asked.contains(at) || wanted(at))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The photos an edit reaches: the targets, with the files stacked
    /// with them when the edit is shared.
    pub fn reach(&self, edit: &sin_catalog::Edit) -> Vec<usize> {
        match edit {
            edit if !edit.shared_in_stacks() => self.targets(),
            sin_catalog::Edit::Rotate(_) => self.with_partners(self.targets(), true),
            _ => self.with_partners(self.targets(), false),
        }
    }

    /// The photo the grid shows for `at`: itself, or the cover of the
    /// stack it is kept under.
    pub fn shown_for(&self, at: usize) -> usize {
        match self.catalog.stacks().cover_of(at) {
            Some(cover) if !self.shown.contains(&at) => cover,
            _ => at,
        }
    }
}

#[cfg(test)]
mod tests;
