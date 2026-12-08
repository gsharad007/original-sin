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
    /// What the thumbnail cache holds, once trimmed.
    Cache(sin_library::thumbs::Usage),
    /// A new limit for the thumbnail cache, in bytes.
    CacheLimit(u64),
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
            Msg::Cache(usage) => {
                self.thumb_usage = Some(usage);
                Vec::new()
            }
            Msg::CacheLimit(limit) => {
                self.thumb_limit = limit;
                self.thumbnails_ahead().into_iter().collect()
            }
        }
    }

    fn open(&mut self, root: PathBuf) -> Vec<Cmd> {
        if matches!(self.status, Status::Opening { .. }) && self.root.as_ref() == Some(&root) {
            return Vec::new();
        }
        if self.root.as_ref() != Some(&root) {
            *self = Self {
                today: self.today,
                thumb_size: self.thumb_size,
                thumb_limit: self.thumb_limit,
                ..Self::default()
            };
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
                let mut commands = self.regroup();
                commands.extend(self.thumbnails_ahead());
                commands
            }
            Err(why) => {
                self.status = Status::Failed(why);
                Vec::new()
            }
        }
    }

    /// Every photo, those shown first, so their thumbnails are made ahead.
    fn thumbnails_ahead(&self) -> Option<Cmd> {
        let root = self.root.clone()?;
        let entries = self.catalog.entries();
        let mut listed = vec![false; entries.len()];
        let photos = self
            .shown
            .iter()
            .copied()
            .chain(0..entries.len())
            .filter(|&at| listed.get_mut(at).is_some_and(|seen| !std::mem::replace(seen, true)))
            .map(|at| (entries[at].path().to_path_buf(), entries[at].facts.content))
            .collect();
        Some(Cmd::MakeThumbnails { root, photos, limit: self.thumb_limit })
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
        found_in(names.iter().map(|n| entry(n, "2024:01:01 00:00:00")).collect())
    }

    fn found_in(entries: Vec<sin_catalog::Entry>) -> Box<Result<Found, String>> {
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
    fn thumbnails_are_made_ahead_for_every_photo_those_shown_first() {
        let mut library = Library::default();
        drop(library.load(Msg::Open("/lib".into())));
        let entries =
            vec![entry("old.jpg", "2020:01:01 00:00:00"), entry("new.jpg", "2024:01:01 00:00:00")];
        let commands = library.load(Msg::Done(found_in(entries)));
        let asked = commands.iter().find_map(|command| match command {
            Cmd::MakeThumbnails { root, photos, .. } => Some((root.clone(), photos.clone())),
            _ => None,
        });
        let (root, photos) = asked.expect("thumbnails asked for");
        assert_eq!(root, std::path::Path::new("/lib"));
        let names: Vec<_> = photos.iter().map(|(path, _)| path.to_string_lossy()).collect();
        assert_eq!(names, ["new.jpg", "old.jpg"], "in the order shown, newest first");
    }

    #[test]
    fn a_new_cache_limit_trims_and_plans_again() {
        let mut library = library(&["a.jpg"]);
        let usage = sin_library::thumbs::Usage { files: 3, bytes: 900 };
        assert!(library.load(Msg::Cache(usage)).is_empty());
        assert_eq!(library.thumb_usage, Some(usage));
        let commands = library.load(Msg::CacheLimit(1 << 30));
        assert_eq!(library.thumb_limit, 1 << 30);
        assert!(
            matches!(commands.as_slice(), [Cmd::MakeThumbnails { limit, .. }] if *limit == 1 << 30)
        );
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
        library.thumb_limit = 1 << 30;
        drop(library.load(Msg::Open("/other".into())));
        assert!(library.query.is_empty() && library.catalog.is_empty());
        assert_eq!(library.thumb_limit, 1 << 30, "a setting, kept");
    }
}
