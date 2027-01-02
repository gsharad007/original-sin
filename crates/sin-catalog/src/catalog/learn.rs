use std::collections::HashMap;

use rayon::prelude::*;
use sin_core::ContentHash;

use super::Catalog;
use crate::entry::{Entry, PlaceName};
use crate::held::Held;
use crate::places::Gazetteer;
use crate::quality::Quality;
use crate::spread::picked;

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
    pub fn see(&mut self, things: impl Fn(ContentHash) -> Vec<String> + Sync) {
        self.entries.par_iter_mut().for_each(|entry| entry.things = things(entry.facts.content));
    }

    /// Gives each entry what was judged of it, by its content.
    pub fn judge(&mut self, quality: impl Fn(ContentHash) -> Option<Quality> + Sync) {
        self.entries.par_iter_mut().for_each(|entry| entry.quality = quality(entry.facts.content));
    }

    /// Gives each entry the words written in it, by its content.
    pub fn read(&mut self, writing: impl Fn(ContentHash) -> Vec<String> + Sync) {
        self.entries.par_iter_mut().for_each(|entry| entry.writing = writing(entry.facts.content));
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
        let photos: Vec<usize> = photos.into_iter().collect();
        let named = picked(&photos, |_, &at| {
            let entry = self.entries.get(at)?;
            let name = named(entry, gazetteer);
            (entry.place_name != name).then_some((at, name))
        });
        if !named.is_empty() {
            self.found.forget_outings();
        }
        for (at, name) in named {
            self.entries
                .get_mut(at)
                .into_iter()
                .for_each(|entry| entry.place_name.clone_from(&name));
        }
    }
}

/// The town and country the photo was taken in.
fn named(entry: &Entry, gazetteer: &Gazetteer) -> Option<Held<PlaceName>> {
    entry.place().and_then(|place| gazetteer.name_of(place))
}
