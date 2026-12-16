//! What photos show, named in the background by a model on this computer,
//! to search by and browse under Things.
//!
//! A photo's words come from three places: the naming model, the
//! description model's labels (such as "birthday" or "screenshot"), and
//! "people" where faces were found. A word the user takes off stays off,
//! whichever gave it.

use std::path::PathBuf;

use sin_core::ContentHash;
use sin_library::faces::Faces;
use sin_library::points::{Point, Points};
use sin_library::things::Things;

use super::history::{Guess, Step};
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
    /// Takes a wrong word off the chosen photos.
    Forget(String),
}

impl Library {
    pub(super) fn things(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Find => self.find_things(),
            Msg::Found(found) if self.tasks.is_running(Kind::Things) => self.found_things(found),
            // WHY: a search abandoned when another library opened
            Msg::Found(_) => Vec::new(),
            Msg::Forget(word) => self.forget_word(&word),
        }
    }

    fn find_things(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.files();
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

    /// Takes what the search found, keeping words taken off meanwhile,
    /// which are then saved again over the search's copy.
    fn found_things(&mut self, found: Result<Things, String>) -> Vec<Cmd> {
        self.tasks.finish(Kind::Things);
        match found {
            Ok(things) => {
                let corrected = self.things.take(things);
                self.see_things();
                let shown = self.catalog.entries().iter().filter(|e| !e.things.is_empty());
                let count = shown.count();
                let photos = if count == 1 { "photo" } else { "photos" };
                self.notice = Some(format!("Found what is in {count} {photos}. See Things."));
                corrected.then(|| Cmd::SaveThings(self.things.clone())).into_iter().collect()
            }
            Err(error) => {
                self.notice = Some(error);
                Vec::new()
            }
        }
    }

    /// Takes a word a model got wrong off the chosen photos that show it,
    /// for good.
    fn forget_word(&mut self, word: &str) -> Vec<Cmd> {
        let mut before = Vec::new();
        for at in self.targets() {
            let Some(entry) = self.catalog.get(at) else { continue };
            let content = entry.facts.content;
            if !entry.things.iter().any(|shown| shown == word) {
                continue;
            }
            if let Some(off) = self.things.forget(content, word) {
                before.push(Guess::Words(content, off));
            }
        }
        self.remember(Step::guesses(before))
    }

    /// Gives each photo its words, then counts them.
    pub(crate) fn see_things(&mut self) {
        let words = Words { things: &self.things, points: &self.points, faces: &self.faces.index };
        self.catalog.see(|content| words.of(content));
        self.recount();
        self.reselect();
    }
}

/// Where photos' words come from.
pub(crate) struct Words<'a> {
    pub(crate) things: &'a Things,
    pub(crate) points: &'a Points,
    pub(crate) faces: &'a Faces,
}

impl Words<'_> {
    /// A photo's words: the naming model's, then "people" if faces were
    /// found, then the description model's labels, less those taken off.
    pub(crate) fn of(&self, content: ContentHash) -> Vec<String> {
        let faced = self.faces.get(content).is_some_and(|found| !found.faces.is_empty());
        let labels = self.points.get(content).into_iter().flat_map(Point::labels);
        self.things.words_and(content, faced.then_some("people").into_iter().chain(labels))
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::Collection;
    use sin_library::faces::{Searched, Spotted};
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
        assert_eq!(library.things(Msg::Find), Vec::<Cmd>::new());
        assert_eq!(library.notice.as_deref(), Some("Every photo has been looked at."));
        drop(library.things(Msg::Found(Err("late".into()))));
        assert_eq!(library.notice.as_deref(), Some("Every photo has been looked at."));
        library.tasks.start(Kind::Things, 0);
        drop(library.things(Msg::Found(Err("no model".into()))));
        assert_eq!(library.notice.as_deref(), Some("no model"));
    }

    fn words(library: &Library) -> Vec<String> {
        library.catalog.entries()[0].things.clone()
    }

    #[test]
    fn a_wrong_word_comes_off_the_chosen_photos_and_back_with_undo() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        library.things = named(&library, "sofa");
        library.see_things();
        library.selected = library.shown.iter().copied().collect();
        let commands = library.things(Msg::Forget("sofa".into()));
        assert!(matches!(&commands[..], [Cmd::SaveThings(saved)] if *saved == library.things));
        assert!(words(&library).is_empty() && library.overview.things.is_empty());
        assert!(library.things(Msg::Forget("sofa".into())).is_empty(), "nothing left to take off");
        let commands = library.undo();
        assert!(commands.iter().any(|command| matches!(command, Cmd::SaveThings(_))));
        assert_eq!(words(&library), ["sofa"]);
    }

    #[test]
    fn people_where_faces_were_found_join_the_words_and_come_off_like_them() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        let first = library.catalog.entries()[0].facts.content;
        let area = sin_catalog::Area { x: 10, y: 10, w: 20, h: 20 };
        let face = Spotted { area, signature: None, apart: false };
        library.faces.index.extend([(first, Searched { recognised: false, faces: vec![face] })]);
        library.things = named(&library, "dog");
        library.see_things();
        assert_eq!(words(&library), ["dog", "people"]);
        library.selected = library.shown.iter().copied().collect();
        let commands = library.things(Msg::Forget("people".into()));
        assert!(matches!(&commands[..], [Cmd::SaveThings(saved)] if *saved == library.things));
        assert_eq!(words(&library), ["dog"]);
        let second = library.catalog.entries()[1].facts.content;
        assert!(library.things.clone().forget(second, "people").is_some(), "b.jpg showed none");
        drop(library.undo());
        assert_eq!(words(&library), ["dog", "people"]);
    }

    #[test]
    fn words_taken_off_during_a_search_stay_off() {
        let mut library = library(&["a.jpg"]);
        let named = named(&library, "sofa");
        library.things = named.clone();
        library.see_things();
        library.focus = Some(0);
        drop(library.things(Msg::Forget("sofa".into())));
        library.tasks.start(Kind::Things, 1);
        let commands = library.things(Msg::Found(Ok(named)));
        assert!(matches!(&commands[..], [Cmd::SaveThings(_)]), "saved over the search's copy");
        assert_eq!(words(&library), Vec::<String>::new());
        library.tasks.start(Kind::Things, 1);
        assert_eq!(library.things(Msg::Found(Ok(library.things.clone()))), Vec::<Cmd>::new());
    }
}
