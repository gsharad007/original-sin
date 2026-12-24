use super::Catalog;
use crate::entry::Entry;
use crate::meta::{Edit, Meta};

impl Catalog {
    /// Applies an edit and returns the entries whose metadata really changed,
    /// each with what it held before, so the change can be undone.
    pub fn apply(&mut self, chosen: &[usize], edit: &Edit) -> Vec<(usize, Meta)> {
        let changed: Vec<(usize, Meta)> = chosen
            .iter()
            .filter_map(|&at| {
                let entry = self.entries.get_mut(at)?;
                let changed = edit.applied(&entry.meta);
                (changed != entry.meta).then(|| (at, std::mem::replace(&mut entry.meta, changed)))
            })
            .collect();
        if !changed.is_empty() && matches!(edit, Edit::Place(_) | Edit::Taken(_)) {
            self.forget_found();
        }
        changed
    }

    /// Moves the chosen photos' times by `seconds`, as when a camera clock was
    /// wrong. Photos with no time are left alone. Returns what changed, with
    /// the metadata it replaced.
    pub fn shift_dates(&mut self, chosen: &[usize], seconds: i64) -> Vec<(usize, Meta)> {
        let shifted = |entry: &Entry| {
            let moved = entry.local()?.unix().checked_add(seconds)?;
            Some(sin_core::LocalSecond::from_unix(moved))
        };
        let edits: Vec<(usize, Edit)> = chosen
            .iter()
            .filter_map(|&at| Some((at, Edit::Taken(Some(shifted(self.entries.get(at)?)?)))))
            .collect();
        edits.iter().flat_map(|(at, edit)| self.apply(&[*at], edit)).collect()
    }

    /// Puts `meta` in place and returns what was there.
    pub fn replace_meta(&mut self, at: usize, meta: Meta) -> Option<Meta> {
        let entry = self.entries.get_mut(at)?;
        let moved = (entry.meta.place, entry.meta.taken) != (meta.place, meta.taken);
        let was = std::mem::replace(&mut entry.meta, meta);
        if moved {
            self.forget_found();
        }
        Some(was)
    }
}
