use std::collections::HashMap;

use sin_core::ContentHash;

use super::Catalog;
use crate::places::Gazetteer;
use crate::quality::Quality;

impl Catalog {
    /// Remembers look-alike hashes worked out after opening; returns how many
    /// entries learned one.
    pub fn learn_looks(
        &mut self,
        found: &HashMap<sin_core::ContentHash, sin_core::VisualHash>,
    ) -> usize {
        let mut learned = 0;
        for entry in &mut self.entries {
            if let Some(visual) = found.get(&entry.facts.content) {
                learned += usize::from(entry.facts.visual.replace(*visual).is_none());
            }
        }
        self.forget_found();
        learned
    }

    /// Gives each entry the words for what it shows, by its content.
    pub fn see(&mut self, things: impl Fn(ContentHash) -> Vec<String>) {
        for entry in &mut self.entries {
            entry.things = things(entry.facts.content);
        }
    }

    /// Gives each entry what was judged of it, by its content.
    pub fn judge(&mut self, quality: impl Fn(ContentHash) -> Option<Quality>) {
        for entry in &mut self.entries {
            entry.quality = quality(entry.facts.content);
        }
    }

    /// Gives each entry the words written in it, by its content.
    pub fn read(&mut self, writing: impl Fn(ContentHash) -> Vec<String>) {
        for entry in &mut self.entries {
            entry.writing = writing(entry.facts.content);
        }
    }

    /// Names the town and country of each photo with a place, from
    /// `gazetteer`.
    pub fn name_places(&mut self, gazetteer: &Gazetteer) {
        self.name_places_of(0..self.len(), gazetteer);
    }

    /// Names the town and country of these photos alone, as when their
    /// places changed.
    pub fn name_places_of(
        &mut self,
        photos: impl IntoIterator<Item = usize>,
        gazetteer: &Gazetteer,
    ) {
        let mut renamed = false;
        for at in photos {
            let Some(entry) = self.entries.get_mut(at) else { continue };
            let name = entry.place().and_then(|place| gazetteer.name_of(place));
            renamed |= entry.place_name != name;
            entry.place_name = name;
        }
        if renamed {
            self.forget_found();
        }
    }
}
