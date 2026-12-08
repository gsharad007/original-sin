//! Opening a library folder and taking in what the background work found.

use std::path::PathBuf;

use sin_catalog::Catalog;
use sin_catalog::places::Gazetteer;
use sin_engine::Progress;
use sin_library::Opened;

use super::{Cmd, Library, Status};

#[derive(Debug)]
pub struct Found {
    pub opened: Opened,
    pub gazetteer: Option<Gazetteer>,
    /// The faces found in earlier searches, from the cache.
    pub faces: sin_library::faces::Faces,
    /// What earlier runs found photos show, from the cache.
    pub things: sin_library::things::Things,
}

#[derive(Debug)]
pub enum Msg {
    Open(PathBuf),
    Reload,
    Progress(Progress),
    Done(Box<Result<Found, String>>),
}

impl Library {
    pub(super) fn load(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Open(root) => self.open(root),
            Msg::Reload => self.root.clone().map(|root| self.open(root)).unwrap_or_default(),
            Msg::Progress(progress) => {
                if matches!(self.status, Status::Opening { .. }) {
                    self.status = Status::Opening { done: progress.done, total: progress.total };
                }
                Vec::new()
            }
            Msg::Done(found) => self.finish(*found),
        }
    }

    fn open(&mut self, root: PathBuf) -> Vec<Cmd> {
        if matches!(self.status, Status::Opening { .. }) && self.root.as_ref() == Some(&root) {
            return Vec::new();
        }
        if self.root.as_ref() != Some(&root) {
            *self = Self { today: self.today, thumb_size: self.thumb_size, ..Self::default() };
        }
        self.root = Some(root.clone());
        self.status = Status::Opening { done: 0, total: 0 };
        vec![Cmd::Open { root }]
    }

    fn finish(&mut self, found: Result<Found, String>) -> Vec<Cmd> {
        match found {
            Ok(Found { opened, gazetteer, faces, things }) => {
                let unreadable = opened.unreadable.len();
                self.things = things;
                self.adopt(opened.catalog, gazetteer);
                self.notice = (unreadable > 0)
                    .then(|| format!("{unreadable} files could not be read and are not shown."));
                self.faces.index = faces;
                self.regroup()
            }
            Err(why) => {
                self.status = Status::Failed(why);
                Vec::new()
            }
        }
    }

    /// Takes a freshly opened catalog, keeping what the user was looking at.
    pub(crate) fn adopt(&mut self, mut catalog: Catalog, gazetteer: Option<Gazetteer>) {
        if let Some(gazetteer) = &gazetteer {
            catalog.name_places(gazetteer);
        }
        catalog.see(|content| self.things.words(content));
        self.catalog = catalog;
        self.gazetteer = gazetteer.or_else(|| self.gazetteer.take());
        self.status = Status::Open;
        self.viewer = None;
        self.history.clear();
        self.details = None;
        self.retouch.leave_photo();
        self.faces.picked = None;
        self.recount();
        self.reselect();
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::Albums;
    use sin_engine::Phase;

    use super::*;
    use crate::app::library::testing::{entry, library};

    fn found(names: &[&str]) -> Box<Result<Found, String>> {
        let entries = names.iter().map(|n| entry(n, "2024:01:01 00:00:00")).collect();
        let opened =
            Opened { catalog: Catalog::new(entries, Albums::default()), unreadable: vec![] };
        Box::new(Ok(Found {
            opened,
            gazetteer: None,
            faces: sin_library::faces::Faces::default(),
            things: sin_library::things::Things::default(),
        }))
    }

    #[test]
    fn opening_shows_progress_then_the_photos() {
        let mut library = Library::default();
        assert_eq!(library.load(Msg::Open("/lib".into())), [Cmd::Open { root: "/lib".into() }]);
        assert!(library.load(Msg::Open("/lib".into())).is_empty());
        let progress = Progress { phase: Phase::Listing, done: 2, total: 5 };
        drop(library.load(Msg::Progress(progress)));
        assert_eq!(library.status, Status::Opening { done: 2, total: 5 });
        drop(library.load(Msg::Done(found(&["a.jpg", "b.jpg"]))));
        assert!(library.is_open());
        assert_eq!(library.shown.len(), 2);
        drop(library.load(Msg::Progress(progress)));
        assert!(library.is_open());
    }

    #[test]
    fn a_failure_is_shown_and_reload_tries_again() {
        let mut library = Library::default();
        assert!(library.load(Msg::Reload).is_empty());
        drop(library.load(Msg::Open("/lib".into())));
        drop(library.load(Msg::Done(Box::new(Err("gone".into())))));
        assert_eq!(library.status, Status::Failed("gone".into()));
        assert_eq!(library.load(Msg::Reload), [Cmd::Open { root: "/lib".into() }]);
    }

    #[test]
    fn another_library_starts_afresh() {
        let mut library = library(&["a.jpg"]);
        library.query = "x".into();
        drop(library.load(Msg::Open("/other".into())));
        assert!(library.query.is_empty() && library.catalog.is_empty());
    }
}
