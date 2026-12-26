//! Taking in the albums, people and favourites an import brought.

use std::path::PathBuf;

use sin_core::Gains;

use super::Change;
use crate::app::library::{Cmd, Library};
use crate::app::tasks::Kind;

impl Library {
    /// Asks for what an import brought to be kept in the library at `root`.
    /// If that one is open it is also taken in here, so that nothing saved
    /// before it is read again drops it.
    pub(crate) fn gained(&mut self, root: PathBuf, gains: Gains) -> Cmd {
        let is_current = self.root.as_ref() == Some(&root);
        // WHY: a reading under way may have passed these already
        self.noticed |= is_current && self.tasks.is_running(Kind::Open);
        if is_current && self.is_open() {
            self.take_in_gains(&gains);
        }
        Cmd::KeepGains { root, gains }
    }

    /// Undoing would put back what was before this, so it is forgotten, as
    /// the reading that follows an import does too.
    fn take_in_gains(&mut self, gains: &Gains) {
        self.catalog.gain(gains);
        self.name_places_of(gains.keys().filter_map(|photo| self.catalog.find(photo)).collect());
        let photos = gains.keys().map(|photo| Change::Photo((photo.clone(), 0)));
        self.changing(photos.chain([Change::Albums]));
        self.history.clear();
        self.recount();
    }
}

#[cfg(test)]
mod tests;
