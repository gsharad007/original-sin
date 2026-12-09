//! What photos show, named in the background by a model on this computer,
//! to search by and browse under Things.

use std::path::PathBuf;

use sin_core::ContentHash;
use sin_library::things::Things;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// Photos to name, skipping those named before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunt {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    pub known: Things,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Find,
    Found(Result<Things, String>),
}

impl Library {
    pub(super) fn things(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Find => self.find_things(),
            Msg::Found(found) if self.tasks.is_running(Kind::Things) => {
                self.no_command(|library| library.found_things(found))
            }
            // From a search since abandoned for another library.
            Msg::Found(_) => Vec::new(),
        }
    }

    fn find_things(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.entries().iter();
        let wanted = entries.filter(|entry| self.things.needs(entry.facts.content));
        let photos: Vec<_> = wanted.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            self.notice = Some("Every photo has been looked at.".to_owned());
            return Vec::new();
        }
        let known = self.things.clone();
        let hunt = Hunt { root, photos, known };
        self.start(Kind::Things, hunt.photos.len(), Cmd::FindThings(hunt))
    }

    fn found_things(&mut self, found: Result<Things, String>) {
        self.tasks.finish(Kind::Things);
        match found {
            Ok(things) => {
                self.things = things;
                self.see_things();
                let shown = self.catalog.entries().iter().filter(|e| !e.things.is_empty());
                let count = shown.count();
                let photos = if count == 1 { "photo" } else { "photos" };
                self.notice = Some(format!("Found what is in {count} {photos}. See Things."));
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// Gives each photo its words from the index, then counts them.
    pub(crate) fn see_things(&mut self) {
        self.catalog.see(|content| self.things.words(content));
        self.recount();
        self.reselect();
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::Collection;
    use sin_things::Seen;

    use super::*;
    use crate::app::library::testing::library;

    fn named(library: &Library, word: &str) -> Things {
        let mut things = library.things.clone();
        let first = library.catalog.entries()[0].facts.content;
        things.extend([(first, vec![Seen { word: word.into(), sure: 90 }])]);
        things
    }

    #[test]
    fn finding_asks_for_the_photos_not_yet_named() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        let commands = library.things(Msg::Find);
        let Some(Cmd::FindThings(hunt)) = commands.first() else { panic!("{commands:?}") };
        assert_eq!((hunt.root.to_str(), hunt.photos.len()), (Some("/lib"), 2));
        assert!(library.tasks.is_running(Kind::Things));
        assert!(library.things(Msg::Find).is_empty(), "one search at a time");
    }

    #[test]
    fn what_was_found_is_searchable_and_listed() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        drop(library.things(Msg::Find));
        let things = named(&library, "dog");
        drop(library.things(Msg::Found(Ok(things))));
        assert!(!library.tasks.is_running(Kind::Things));
        assert_eq!(library.notice.as_deref(), Some("Found what is in 1 photo. See Things."));
        assert_eq!(library.overview.things, [("dog".to_owned(), 1)]);
        library.collection = Collection::Thing("dog".into());
        library.reselect();
        assert_eq!(library.shown.len(), 1);
    }

    #[test]
    fn nothing_left_to_name_says_so_and_failures_are_told() {
        let mut library = library(&["a.jpg"]);
        library.things = named(&library, "cat");
        assert_eq!(library.things(Msg::Find), [] as [Cmd; 0]);
        assert_eq!(library.notice.as_deref(), Some("Every photo has been looked at."));
        drop(library.things(Msg::Found(Err("late".into()))));
        assert_eq!(library.notice.as_deref(), Some("Every photo has been looked at."));
        library.tasks.start(Kind::Things, 0);
        drop(library.things(Msg::Found(Err("no model".into()))));
        assert_eq!(library.notice.as_deref(), Some("no model"));
    }
}
