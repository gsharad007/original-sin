//! Files made or found while the library is open, added to it.

use sin_catalog::{Entry, Meta};
use sin_core::Facts;

use crate::app::library::Library;

impl Library {
    /// Adds a file now in the library's folder, saying of it what it says
    /// of itself and naming its place.
    pub(in crate::app::library) fn add_file(&mut self, facts: Facts) -> Option<usize> {
        let meta = facts.said.as_deref().map(Meta::told).unwrap_or_default();
        let at = self.catalog.add(Entry::new(facts, meta))?;
        self.name_places_of(vec![at]);
        Some(at)
    }

    /// Names the places of these photos, if the names are here.
    pub(in crate::app::library) fn name_places_of(&mut self, photos: Vec<usize>) {
        if let Some(gazetteer) = &self.gazetteer {
            self.catalog.name_places_of(photos, gazetteer);
        }
    }

    /// Adds a photo now in the library's folder, with the focus on it.
    pub(super) fn add_made(&mut self, facts: Facts) {
        if let Some(at) = self.add_file(facts) {
            self.recount();
            self.reselect();
            self.selected.clear();
            self.focus = self.shown.contains(&at).then_some(at);
        }
    }
}
