//! What is found by going through every photo, kept until a change to the
//! photos could make it different: finding it again after each star given
//! would hold up a large library.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use super::Catalog;
use crate::copies::Copies;
use crate::events::{self, Event};
use crate::quality;
use crate::stacks::Stacks;
use crate::trips::{self, Trip};

#[derive(Clone, Debug, Default)]
pub(super) struct Found {
    pub(super) copies: OnceLock<Copies>,
    pub(super) stacks: OnceLock<Stacks>,
    bursts: OnceLock<Vec<Vec<usize>>>,
    events: OnceLock<Vec<Event>>,
    trips: OnceLock<Vec<Trip>>,
}

impl Catalog {
    /// The groups of copies and of look-alikes; a virtual copy is no copy
    /// of its photo.
    pub fn copies(&self) -> &Copies {
        self.found.copies.get_or_init(|| self.find_copies())
    }

    /// RAW+JPEG pairs and Live Photos, by position.
    pub fn stacks(&self) -> &Stacks {
        self.found.stacks.get_or_init(|| Stacks::find(&self.entries))
    }

    /// Runs of photos taken one after another by one camera.
    pub fn bursts(&self) -> &[Vec<usize>] {
        self.found.bursts.get_or_init(|| quality::bursts(&self.entries))
    }

    /// The best photo of each burst whose photos were all judged. Unless
    /// pairs are taken `apart`, a file kept with a photo is left out.
    pub fn best_of_bursts(&self, apart: bool) -> BTreeSet<usize> {
        let counts = |at: &usize| apart || self.stacks().cover_of(*at).is_none();
        let bursts = self.bursts().iter();
        let bursts = bursts.map(|burst| burst.iter().copied().filter(counts).collect::<Vec<_>>());
        bursts.filter_map(|burst| quality::best_of(&burst, &self.entries)).collect()
    }

    /// The events among the photos, oldest first.
    pub fn events(&self) -> &[Event] {
        self.found.events.get_or_init(|| events::find(&self.entries))
    }

    /// The trips among the photos, oldest first.
    pub fn trips(&self) -> &[Trip] {
        self.found.trips.get_or_init(|| trips::find(&self.entries))
    }

    /// Finds everything again when next asked, as when photos came, went
    /// or changed their time or place.
    pub(super) fn forget_found(&mut self) {
        self.found = Found::default();
    }
}
