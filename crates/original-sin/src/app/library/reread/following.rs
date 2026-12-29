//! Going on where the user was once the library was read again: the photo
//! in the viewer stays there, and changes to photos still as they were can
//! be undone.

use sin_catalog::{Catalog, Entry};
use sin_core::ContentHash;

use crate::app::library::organise::Identity;
use crate::app::library::{Library, Viewer};

/// The viewer with what finds its photos in another catalog.
pub(in crate::app::library) struct Viewing {
    viewer: Viewer,
    photo: (Identity, ContentHash),
    compare: Vec<Identity>,
    /// The photos it is one of.
    shown: Vec<Identity>,
}

impl Library {
    pub(in crate::app::library) fn viewing(&self) -> Option<Viewing> {
        let viewer = self.viewer.clone()?;
        let content = self.catalog.get(viewer.at)?.facts.content;
        let compare = self.identities(viewer.compare.iter().copied());
        let shown = self.identities(self.shown.iter().copied());
        Some(Viewing { photo: (self.identity(viewer.at)?, content), compare, shown, viewer })
    }

    /// Shows the same photo as before, as it was shown, or leaves the viewer
    /// if it is gone. What was half done to one written over is dropped.
    pub(in crate::app::library) fn view_again(&mut self, viewing: Option<Viewing>) {
        let kept =
            viewing.and_then(|Viewing { viewer, photo: (photo, content), compare, shown }| {
                self.shown = self.found(&shown);
                let at = self.found(std::slice::from_ref(&photo)).pop()?;
                let compare = self.found(&compare);
                let is_same = self.catalog.get(at)?.facts.content == content;
                Some((Viewer { at, compare, ..viewer }, is_same))
            });
        if !kept.as_ref().is_some_and(|(_, is_same)| *is_same) {
            self.details = None;
            self.retouch.leave_photo();
            self.faces.picked = None;
        }
        self.viewer = kept.map(|(viewer, _)| viewer);
    }

    /// Keeps what can still be undone in `read`: changes to photos of which
    /// the same is said there as here.
    pub(in crate::app::library) fn keep_steps(&mut self, read: &Catalog) {
        let place = |at: usize| {
            let here = self.catalog.get(at)?;
            let there = read.find_copy(here.path(), here.copy)?;
            is_said_the_same(here, read.get(there)?).then_some(there)
        };
        let has_same_albums = self.catalog.albums == read.albums;
        self.history.follow(place, has_same_albums);
    }
}

fn is_said_the_same(one: &Entry, other: &Entry) -> bool {
    one.meta == other.meta
}

#[cfg(test)]
mod tests;
