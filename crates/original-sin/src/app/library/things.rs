//! What photos show, named in the background by a model on this computer,
//! to search by and browse under Things.

use std::path::PathBuf;

use sin_core::ContentHash;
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
            // From a search since abandoned for another library.
            Msg::Found(_) => Vec::new(),
            Msg::Forget(word) => self.forget_word(&word),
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

    /// Takes a word the model got wrong off the chosen photos, for good:
    /// they are not looked at again.
    fn forget_word(&mut self, word: &str) -> Vec<Cmd> {
        let mut before = Vec::new();
        for at in self.targets() {
            let Some(content) = self.catalog.get(at).map(|entry| entry.facts.content) else {
                continue;
            };
            if let Some(seen) = self.things.forget(content, word) {
                before.push(Guess::Words(content, seen));
            }
        }
        self.remember(Step::guesses(before))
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
        assert_eq!(words(&library), [] as [String; 0]);
        library.tasks.start(Kind::Things, 1);
        assert_eq!(library.things(Msg::Found(Ok(library.things.clone()))), [] as [Cmd; 0]);
    }
}
