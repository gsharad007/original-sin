//! Copies and look-alikes: how alike photos must be to be shown together,
//! reading whether two hold one picture, and letting the spare ones go.

use std::path::PathBuf;

use sin_catalog::{Collection, Kin, Likeness};
use sin_core::ContentHash;
use sin_sight::points::NEAR_DUPLICATE;

use super::history::Step;
use super::organise::{Ask, Asked};
use super::{Cmd, Library, plural};

/// How alike the model must find two photos for them to be loosely alike:
/// a little less than for near-duplicates, and more than it finds
/// different photos.
const LOOSELY: f32 = 0.86;

/// What is said before spare copies are rejected.
const SPARES: &str = "Each is the same file as a better one, or holds the same picture. The best \
    of each stays, and takes the stars, tags, people and albums of the others. Nothing is \
    deleted: they are marked rejected, and Undo takes that back.";

/// The copies as they are looked for and shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Alikes {
    pub likeness: Likeness,
    /// Whether the pictures of photos are being read to compare them.
    pub reading: bool,
}

#[derive(Debug)]
pub enum Msg {
    /// How alike photos must be to be shown together.
    Likeness(Likeness),
    /// The hashes of the pictures read.
    Pictures(Vec<(ContentHash, ContentHash)>),
    /// Reject every spare copy, once the user says yes.
    AskSpares,
}

/// The photos whose pictures to read, to tell copies with other details
/// from photos that only look alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
}

impl Library {
    pub(super) fn alikes(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Likeness(likeness) => self.set_likeness(likeness).into_iter().collect(),
            Msg::Pictures(found) => self.no_command(|library| library.took_pictures(found)),
            Msg::AskSpares => self.no_command(Self::ask_spares),
        }
    }

    fn set_likeness(&mut self, likeness: Likeness) -> Option<Cmd> {
        self.alikes.likeness = likeness;
        self.catalog.set_likeness(likeness);
        self.reselect();
        self.read_pictures()
    }

    /// While copies are shown, reads the pictures of those that may be the
    /// same but for their details.
    pub(super) fn read_pictures(&mut self) -> Option<Cmd> {
        let root = self.root.clone()?;
        if self.collection != Collection::Duplicates || self.alikes.reading {
            return None;
        }
        let mut photos = self.catalog.unsure_pictures();
        photos.retain(|(path, _)| !self.is_away(path));
        self.alikes.reading = !photos.is_empty();
        self.alikes.reading.then_some(Cmd::ReadPictures(Reading { root, photos }))
    }

    fn took_pictures(&mut self, found: Vec<(ContentHash, ContentHash)>) {
        self.alikes.reading = false;
        self.catalog.learn_pictures(found);
        if self.collection == Collection::Duplicates {
            self.reselect();
        }
    }

    /// Before copies and look-alikes are shown, finds the photos the
    /// description model sees as near-duplicates, once for each catalog
    /// and set of points.
    pub(super) fn liken(&mut self) {
        if self.collection == Collection::Duplicates && !self.catalog.is_likened() {
            let least = least(self.alikes.likeness);
            let points = &self.points;
            self.catalog.liken(|content| points.get(content), |a, b| a.near_duplicate(b, least));
        }
    }

    /// The spare copies, each with the better photo it is one of. Neither
    /// is on a disk that is not plugged in.
    fn spares(&self) -> Vec<(usize, usize)> {
        self.catalog.spares(|path| !self.is_away(path))
    }

    fn ask_spares(&mut self) {
        let spares = self.spares().len();
        if spares == 0 {
            self.notice = Some("There are no spare copies to let go of.".to_owned());
            return;
        }
        let question = format!("Reject {}?", plural(spares, "spare copy", "spare copies"));
        let ask = Ask { job: Asked::Spares, question, detail: SPARES, action: "Reject them" };
        self.organising.ask = Some(ask);
    }

    /// Rejects the spare copies, as asked.
    pub(super) fn reject_spares(&mut self) -> Vec<Cmd> {
        let albums = self.catalog.albums.clone();
        let spares = self.spares();
        let rejected = plural(spares.len(), "spare copy", "spare copies");
        let changed = self.catalog.reject_spares(spares);
        self.notice = Some(format!("Rejected {rejected}, keeping the best of each."));
        self.remember(Step { metas: changed, ..Step::albums(albums, Vec::new()) })
    }

    /// What the photo is to a better one, while copies are shown.
    #[must_use]
    pub fn kin_shown(&self, at: usize) -> Option<Kin> {
        // WHY: finding copies takes long in a large library, so not before they are shown
        let shown = self.collection == Collection::Duplicates;
        shown.then(|| self.catalog.copies().kin.get(&at).map(|(kin, _)| *kin)).flatten()
    }
}

/// How alike the model must find two photos.
const fn least(likeness: Likeness) -> f32 {
    match likeness {
        Likeness::Loose => LOOSELY,
        _ => NEAR_DUPLICATE,
    }
}

#[cfg(test)]
mod tests;
