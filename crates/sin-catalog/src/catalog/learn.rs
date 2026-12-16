use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use sin_core::ContentHash;

use super::Catalog;
use crate::places::Gazetteer;
use crate::quality::{self, Quality};
use crate::trips::{self, Trip};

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

    /// Runs of photos taken one after another by one camera.
    pub fn bursts(&self) -> Vec<Vec<usize>> {
        quality::bursts(&self.entries)
    }

    /// The best photo of each burst.
    pub fn best_of_bursts(&self) -> BTreeSet<usize> {
        self.bursts().iter().filter_map(|burst| quality::best_of(burst, &self.entries)).collect()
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
        let mut renamed = false;
        for entry in &mut self.entries {
            let name = entry.place().and_then(|p| gazetteer.name_of(p));
            if entry.place_name != name {
                entry.place_name = name;
                renamed = true;
            }
        }
        if renamed {
            self.forget_trips();
        }
    }

    /// The trips among the photos, oldest first.
    pub fn trips(&self) -> &[Trip] {
        self.trips.get_or_init(|| trips::find(&self.entries))
    }

    pub(super) fn forget_trips(&mut self) {
        self.trips = OnceLock::new();
    }
}
