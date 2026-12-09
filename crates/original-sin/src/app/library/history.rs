//! Undo and redo for what the user says about photos and albums.
//!
//! Every change is kept as what it replaced. Undoing puts that back and
//! keeps what it removed, so the same step can be redone.

use std::collections::BTreeSet;

use sin_catalog::{Albums, Meta};

use super::{Cmd, Library};

/// How many steps are kept; the oldest are forgotten first.
pub const DEPTH: usize = 200;

/// One change, as the photo metadata and albums it replaced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub metas: Vec<(usize, Meta)>,
    pub albums: Option<Albums>,
}

impl Step {
    pub const fn metas(metas: Vec<(usize, Meta)>) -> Self {
        Self { metas, albums: None }
    }

    pub const fn albums(albums: Albums) -> Self {
        Self { metas: Vec::new(), albums: Some(albums) }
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
        self.metas.is_empty() && self.albums.is_none()
    }
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl History {
    fn record(&mut self, step: Step) {
        self.undo.push(step);
        if self.undo.len() > DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub const fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub const fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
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
        let inverse = Step { metas, albums };
        let commands = self.refresh(&inverse);
        (inverse, commands)
    }

    fn refresh(&mut self, step: &Step) -> Vec<Cmd> {
        let renamed = step.metas.iter().any(|(at, before)| {
            self.catalog.get(*at).is_some_and(|entry| entry.meta.people != before.people)
        });
        let mut commands = self.persist(step);
        if renamed {
            commands.extend(self.regroup());
        }
        commands
    }

    /// Recounts, reshows and asks for the changed sidecars to be written.
    fn persist(&mut self, step: &Step) -> Vec<Cmd> {
        if let Some(gazetteer) = &self.gazetteer {
            self.catalog.name_places(gazetteer);
        }
        self.recount();
        self.reselect();
        self.sync_drafts();
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = step.metas.iter().filter_map(|&(at, _)| self.catalog.get(at));
        let items: Vec<_> = entries.map(|e| (e.path().to_path_buf(), e.meta.clone())).collect();
        self.tasks.add(crate::app::tasks::Kind::Save, items.len());
        let mut commands = Vec::new();
        if !items.is_empty() {
            commands.push(Cmd::Write { root: root.clone(), items });
        }
        if step.albums.is_some() {
            commands.push(Cmd::SaveAlbums { root, albums: self.catalog.albums.clone() });
        }
        commands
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
        assert_eq!(library.undo(), [] as [Cmd; 0]);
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
}
