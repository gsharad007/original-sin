//! Undo and redo for what the user says about photos and albums.
//!
//! Every change is kept as what it replaced. Undoing puts that back and
//! keeps what it removed, so the same step can be redone.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sin_catalog::{Albums, Area, Edit, Held, Meta, Moves, Query};
use sin_core::ContentHash;

use super::family::Shared;
use super::reread::Change;
use super::{Cmd, Library};

/// How many steps are kept; the oldest are forgotten first.
pub(crate) const DEPTH: usize = 200;

/// A model's guess the user put right, as it was before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Guess {
    /// The words taken off a photo.
    Words(ContentHash, Vec<String>),
    /// Whether a face in a photo was out of the groups.
    Apart(ContentHash, Area, bool),
}

/// One change, as the photo metadata, albums and guesses it replaced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Step {
    pub metas: Vec<(usize, Held<Meta>)>,
    pub albums: Option<Albums>,
    pub guesses: Vec<Guess>,
    /// How albums made or deleted were shared.
    pub shares: Vec<Shared>,
}

impl Step {
    #[must_use]
    pub(crate) const fn metas(metas: Vec<(usize, Held<Meta>)>) -> Self {
        Self { metas, albums: None, guesses: Vec::new(), shares: Vec::new() }
    }

    #[must_use]
    pub(crate) const fn albums(albums: Albums, shares: Vec<Shared>) -> Self {
        Self { metas: Vec::new(), albums: Some(albums), guesses: Vec::new(), shares }
    }

    #[must_use]
    pub(crate) const fn guesses(guesses: Vec<Guess>) -> Self {
        Self { metas: Vec::new(), albums: None, guesses, shares: Vec::new() }
    }

    /// Keeps only the first state seen for each photo: the one from before
    /// the whole step.
    fn tidy(mut self, albums_now: &Albums) -> Self {
        let mut seen = BTreeSet::new();
        self.metas.retain(|(at, _)| seen.insert(*at));
        self.albums = self.albums.filter(|before| before != albums_now);
        self
    }

    const fn is_empty(&self) -> bool {
        self.metas.is_empty() && self.albums.is_none() && self.guesses.is_empty()
    }
}

/// The last change made to photos, to make to others again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Last {
    Edits(Vec<Edit>),
    Album(String),
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    pub(crate) last: Option<Last>,
}

impl Step {
    fn follow(&mut self, place: &impl Fn(usize) -> Option<usize>, has_same_albums: bool) {
        self.metas.retain_mut(|(at, _)| place(*at).map(|now| *at = now).is_some());
        self.albums = self.albums.take().filter(|_| has_same_albums);
        self.shares.retain(|_| has_same_albums);
    }

    fn move_on(&mut self, moves: &mut Moves) {
        self.albums.iter_mut().for_each(|albums| albums.follow(moves));
        self.shares
            .iter_mut()
            .filter_map(|(_, share)| share.as_mut())
            .for_each(|s| s.follow(moves));
    }
}

impl History {
    fn record(&mut self, step: Step) {
        self.undo.push(step);
        if self.undo.len() > DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Moves every step on to where its photos are now, as `place` says, and
    /// drops what cannot be put back: changes to photos it has no place for
    /// and, unless they are the same, to albums.
    pub(crate) fn follow(&mut self, place: impl Fn(usize) -> Option<usize>, has_same_albums: bool) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.follow(&place, has_same_albums);
        }
        self.undo.retain(|step| !step.is_empty());
        self.redo.retain(|step| !step.is_empty());
    }

    /// Has the albums kept in every step follow photos to their new paths.
    pub(crate) fn move_on(&mut self, moves: &mut Moves) {
        self.undo.iter_mut().chain(&mut self.redo).for_each(|step| step.move_on(moves));
    }

    #[must_use]
    pub const fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[must_use]
    pub const fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Forgets every step. They are freed away from here, as that takes
    /// longer than the window may wait when they changed many photos.
    pub fn clear(&mut self) {
        let steps = std::mem::take(self);
        rayon::spawn(move || drop(steps));
    }
}

impl Library {
    /// Keeps a change for undo, then recounts, reshows and saves what it
    /// touched.
    pub(crate) fn remember(&mut self, step: Step) -> Vec<Cmd> {
        let step = step.tidy(&self.catalog.albums);
        if step.is_empty() {
            return Vec::new();
        }
        let commands = self.refresh(&step);
        self.history.record(step);
        commands
    }

    pub(crate) fn undo(&mut self) -> Vec<Cmd> {
        let Some(step) = self.history.undo.pop() else { return Vec::new() };
        let (inverse, commands) = self.restore(step);
        self.history.redo.push(inverse);
        self.notice = Some("Undone.".to_owned());
        commands
    }

    pub(crate) fn redo(&mut self) -> Vec<Cmd> {
        let Some(step) = self.history.redo.pop() else { return Vec::new() };
        let (inverse, commands) = self.restore(step);
        self.history.undo.push(inverse);
        self.notice = Some("Redone.".to_owned());
        commands
    }

    /// Puts a step's states back and returns the states it displaced.
    fn restore(&mut self, step: Step) -> (Step, Vec<Cmd>) {
        let metas = step.metas.into_iter();
        let metas = metas.filter_map(|(at, meta)| Some((at, self.catalog.replace_meta(at, meta)?)));
        let metas = metas.collect();
        let albums = step.albums.map(|albums| std::mem::replace(&mut self.catalog.albums, albums));
        let guesses =
            step.guesses.into_iter().filter_map(|guess| self.restore_guess(guess)).collect();
        let shares = step.shares.into_iter().rev().map(|shared| self.share_as(shared)).collect();
        let inverse = Step { metas, albums, guesses, shares };
        let mut commands = self.refresh(&inverse);
        if inverse.guesses.iter().any(|guess| matches!(guess, Guess::Apart(..))) {
            commands.extend(self.regroup());
        }
        (inverse, commands)
    }

    /// Puts a guess back as it was, and returns it as it is now.
    fn restore_guess(&mut self, guess: Guess) -> Option<Guess> {
        let (things, faces) = (&mut self.things, &mut self.faces.index);
        Some(match guess {
            Guess::Words(content, off) => Guess::Words(content, things.put_off(content, off)),
            Guess::Apart(content, area, apart) => {
                Guess::Apart(content, area, faces.set_apart(content, area, apart)?)
            }
        })
    }

    fn refresh(&mut self, step: &Step) -> Vec<Cmd> {
        let renamed = step.metas.iter().any(|(at, before)| {
            self.catalog.get(*at).is_some_and(|entry| entry.meta.people != before.people)
        });
        let mut commands = self.persist(step);
        if renamed {
            commands.extend(self.regroup());
        }
        commands.extend(self.keep_guesses(&step.guesses));
        commands
    }

    /// Shows and saves the guesses a step changed: words at once, faces
    /// out of their groups when the groups are next made.
    fn keep_guesses(&mut self, guesses: &[Guess]) -> Vec<Cmd> {
        let mut commands = Vec::new();
        if guesses.iter().any(|guess| matches!(guess, Guess::Words(..))) {
            self.changing([Change::Things]);
            self.see_things();
            commands.push(Cmd::SaveThings(self.things.clone()));
        }
        if guesses.iter().any(|guess| matches!(guess, Guess::Apart(..))) {
            self.changing([Change::Faces]);
            commands.push(Cmd::SaveFaces(self.faces.index.clone()));
        }
        commands
    }

    /// Recounts, reshows and asks for the changed sidecars to be written.
    fn persist(&mut self, step: &Step) -> Vec<Cmd> {
        let moved = step.metas.iter().filter(|(at, before)| {
            self.catalog.get(*at).is_some_and(|entry| entry.meta.place != before.place)
        });
        self.name_places_of(moved.map(|&(at, _)| at).collect());
        self.catalog.recount(&mut self.overview, &step.metas);
        if !self.stays(step) {
            self.reselect();
        }
        self.sync_drafts();
        self.save(step)
    }

    /// Whether the photos shown, and their order, are surely what they were
    /// before the step.
    fn stays(&self, step: &Step) -> bool {
        let is_plain = self.highlights.is_none() && self.asked.is_none() && !self.by_description;
        let same_albums = step.albums.is_none() && step.guesses.is_empty();
        let query = Query::parse(&self.query);
        is_plain
            && same_albums
            && self.read_question().is_none_or(|question| !question.sure)
            && self.catalog.stays((&self.collection, &query, self.sort), &step.metas)
    }

    /// Writes what `step` changed: sidecars and albums.
    fn save(&mut self, step: &Step) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = step.metas.iter().filter_map(|&(at, _)| self.catalog.get(at));
        let items: Vec<_> =
            entries.map(|e| (e.path().to_path_buf(), e.copy, e.meta.clone())).collect();
        self.saving(&items);
        let mut commands = Vec::new();
        if !items.is_empty() {
            commands.push(Cmd::Write { root: root.clone(), items });
        }
        commands.extend(self.save_albums(step, root));
        commands
    }

    /// Writes the albums, and how they are shared, if `step` changed them.
    fn save_albums(&mut self, step: &Step, root: PathBuf) -> Vec<Cmd> {
        if step.albums.is_none() {
            return Vec::new();
        }
        self.changing([Change::Albums]);
        let albums = Cmd::SaveAlbums { root, albums: self.catalog.albums.clone() };
        let shares = if step.shares.is_empty() { Vec::new() } else { self.save_shares() };
        std::iter::once(albums).chain(shares).collect()
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::{Edit, Rating};

    use super::*;
    use crate::app::library::edit::Msg;
    use crate::app::library::testing::library;

    fn stars(library: &Library) -> u8 {
        library.catalog.entries()[0].meta.rating.stars()
    }

    #[test]
    fn edits_undo_and_redo_in_order() {
        let mut library = library(&["a.jpg"]);
        for n in [2, 4] {
            drop(library.edit(Msg::Apply(Edit::Rate(Rating::new(n).expect("stars")))));
        }
        assert!(library.history.can_undo() && !library.history.can_redo());
        assert!(matches!(&library.undo()[..], [Cmd::Write { .. }]));
        assert_eq!(stars(&library), 2);
        drop(library.undo());
        assert_eq!(stars(&library), 0);
        assert_eq!(library.undo(), Vec::<Cmd>::new());
        drop(library.redo());
        assert_eq!(stars(&library), 2);
        drop(library.edit(Msg::Apply(Edit::Favorite(true))));
        assert!(!library.history.can_redo() && library.redo().is_empty());
    }

    #[test]
    fn album_changes_undo_with_the_albums_file() {
        let mut library = library(&["a.jpg"]);
        drop(library.edit(Msg::Draft(crate::app::library::Field::Album, "Trip".into())));
        drop(library.edit(Msg::Commit(crate::app::library::Field::Album)));
        assert_eq!(library.catalog.albums.count("Trip"), 1);
        assert!(matches!(&library.undo()[..], [Cmd::SaveAlbums { .. }]));
        assert_eq!(library.catalog.albums.count("Trip"), 0);
    }

    #[test]
    fn history_forgets_its_oldest_steps_and_clears() {
        let mut library = library(&["a.jpg"]);
        for n in 0..=DEPTH {
            drop(library.edit(Msg::Apply(Edit::Caption(Some(n.to_string())))));
        }
        let mut undone = 0;
        while !library.undo().is_empty() {
            undone += 1;
        }
        assert_eq!(undone, DEPTH);
        assert_eq!(library.catalog.entries()[0].meta.caption.as_deref(), Some("0"));
        library.history.clear();
        assert!(!library.history.can_redo());
    }

    #[test]
    fn steps_stay_for_as_long_as_their_photos_have_a_place() {
        let mut library = library(&["a.jpg"]);
        for caption in ["one", "two"] {
            drop(library.edit(Msg::Apply(Edit::Caption(Some(caption.into())))));
        }
        drop(library.undo());
        let left = |library: &Library| (library.history.can_undo(), library.history.can_redo());
        library.history.follow(Some, false);
        assert_eq!(left(&library), (true, true));
        library.history.follow(|_| None, true);
        assert_eq!(left(&library), (false, false));
    }
}
