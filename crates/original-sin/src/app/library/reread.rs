//! What stays as the user has it when the library is read again while it
//! is on screen: what was changed since the reading began, which it may
//! have missed, and the photos chosen, which are at other places in the
//! new catalog.

mod following;
mod gained;
mod outside;

use std::path::PathBuf;

use sin_catalog::{Catalog, Meta};

use super::Library;
use super::load::Found;
use super::organise::{Identity, Renaming};
use crate::app::tasks::Kind;
pub(super) use outside::told;

/// Something the user changed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    /// What is said about a photo or virtual copy.
    Photo(Identity),
    Albums,
    Shares,
    /// What the models found photos to show.
    Things,
    Faces,
}

/// The photos chosen, by what finds them in another catalog.
pub(super) struct Chosen {
    selected: Vec<Identity>,
    focus: Vec<Identity>,
    anchor: Vec<Identity>,
    renaming: Vec<Identity>,
    /// The photo whose fields hold something typed and not yet kept.
    typing: Option<Identity>,
}

impl Library {
    /// Notes what is being changed while the library is read, for the
    /// reading may miss it. What was changed before is on disk by the time
    /// the reading begins.
    pub(super) fn changing(&mut self, changes: impl IntoIterator<Item = Change>) {
        if self.tasks.is_running(Kind::Open) {
            self.changed.extend(changes);
        }
    }

    /// Counts these photos' details as on their way to disk.
    pub(super) fn saving(&mut self, items: &[(PathBuf, u16, Meta)]) {
        self.tasks.add(Kind::Save, items.len());
        self.changing(items.iter().map(|(path, copy, _)| Change::Photo((path.clone(), *copy))));
    }

    /// Puts what was changed since the reading began into what was read.
    pub(super) fn keep_changes(&mut self, found: &mut Found) {
        for change in std::mem::take(&mut self.changed) {
            self.keep(change, found);
        }
    }

    fn keep(&self, change: Change, found: &mut Found) {
        let read = &mut found.opened.catalog;
        match change {
            Change::Photo(photo) => self.keep_photo(read, &photo),
            Change::Albums => read.albums.clone_from(&self.catalog.albums),
            Change::Shares => found.shares.clone_from(&self.shares),
            Change::Things => found.things.clone_from(&self.things),
            Change::Faces => found.faces.clone_from(&self.faces.index),
        }
    }

    /// Says of the photo in `read` what is said of it here, with a virtual
    /// copy made since added.
    fn keep_photo(&self, read: &mut Catalog, (path, copy): &Identity) {
        let here = self.catalog.find_copy(path, *copy).and_then(|at| self.catalog.get(at));
        let there = read.find_copy(path, *copy).or_else(|| {
            let photo = read.find(path)?;
            read.add_copy(photo)
        });
        if let Some((entry, at)) = here.zip(there) {
            drop(read.replace_meta(at, entry.meta.clone()));
        }
    }

    /// The photos chosen now, to choose again in another catalog.
    pub(super) fn chosen(&self) -> Chosen {
        let renaming = self.organising.renaming.as_ref();
        Chosen {
            selected: self.identities(self.selected.iter().copied()),
            focus: self.identities(self.focus),
            anchor: self.identities(self.anchor),
            renaming: self.identities(renaming.iter().flat_map(|r| r.photos.iter().copied())),
            typing: self.typing(),
        }
    }

    fn identities(&self, photos: impl IntoIterator<Item = usize>) -> Vec<Identity> {
        photos.into_iter().filter_map(|at| self.identity(at)).collect()
    }

    /// The photo in focus, if its fields hold something not yet kept.
    fn typing(&self) -> Option<Identity> {
        let unkept = |(field, kept): &(_, String)| self.draft(*field) != kept;
        let typing = self.kept_drafts().iter().any(unkept);
        self.current().filter(|_| typing).and_then(|at| self.identity(at))
    }

    /// Chooses the photos again that are still there.
    pub(super) fn choose_again(&mut self, chosen: &Chosen) {
        self.focus = self.found(&chosen.focus).pop();
        self.anchor = self.found(&chosen.anchor).pop();
        self.selected = self.found(&chosen.selected).into_iter().collect();
        self.rename_again(self.found(&chosen.renaming));
        let current = self.current().and_then(|at| self.identity(at));
        if chosen.typing.is_none() || chosen.typing != current {
            self.sync_drafts();
        }
    }

    /// Where these photos are now, without those that are gone.
    fn found(&self, photos: &[Identity]) -> Vec<usize> {
        let find = |(path, copy): &Identity| self.catalog.find_copy(path, *copy);
        photos.iter().filter_map(find).collect()
    }

    /// Goes on renaming these photos, if any are left.
    fn rename_again(&mut self, photos: Vec<usize>) {
        let renaming = self.organising.renaming.take().filter(|_| !photos.is_empty());
        self.organising.renaming = renaming.map(|renaming| Renaming { photos, ..renaming });
    }
}

#[cfg(test)]
mod tests;
