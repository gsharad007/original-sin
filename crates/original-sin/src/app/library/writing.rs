//! Words written in photos, read in the background by models on this
//! computer, to search by.

use std::path::PathBuf;

use sin_core::ContentHash;
use sin_library::writing::Writing;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// Photos to read, skipping those read before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub root: PathBuf,
    pub photos: Vec<(PathBuf, ContentHash)>,
    pub known: Writing,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Read,
    Done(Result<Writing, String>),
}

impl Library {
    pub(super) fn writing(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Read => self.read_writing(),
            Msg::Done(read) if self.tasks.is_running(Kind::Writing) => {
                self.no_command(|library| library.writing_read(read))
            }
            // From a reading since abandoned for another library.
            Msg::Done(_) => Vec::new(),
        }
    }

    fn read_writing(&mut self) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = self.catalog.entries().iter().filter(|entry| !entry.is_video());
        let wanted = entries.filter(|entry| self.writing.needs(entry.facts.content));
        let photos: Vec<_> = wanted.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            self.notice = Some("Every photo has been read.".to_owned());
            return Vec::new();
        }
        let reading = Reading { root, photos, known: self.writing.clone() };
        self.start(Kind::Writing, reading.photos.len(), Cmd::ReadWriting(reading))
    }

    fn writing_read(&mut self, read: Result<Writing, String>) {
        self.tasks.finish(Kind::Writing);
        match read {
            Ok(writing) => {
                self.writing = writing;
                self.read_photos();
                let written = self.catalog.entries().iter().filter(|e| !e.writing.is_empty());
                let count = written.count();
                let photos = if count == 1 { "photo has" } else { "photos have" };
                self.notice =
                    Some(format!("{count} {photos} words in them. Search with text:word."));
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// Gives each photo the words written in it, then searches again.
    pub(crate) fn read_photos(&mut self) {
        self.catalog.read(|content| self.writing.words(content));
        self.reselect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;

    /// The library's writing, with this word read in its first photo.
    fn read(library: &Library, word: &str) -> Writing {
        let mut writing = library.writing.clone();
        let first = library.catalog.entries()[0].facts.content;
        writing.extend([(first, vec![word.to_owned()])]);
        writing
    }

    #[test]
    fn photos_are_read_once_and_searched_by_their_words() {
        let mut library = library(&["a.jpg"]);
        let commands = library.writing(Msg::Read);
        let Some(Cmd::ReadWriting(reading)) = commands.first() else { panic!("{commands:?}") };
        assert_eq!(reading.photos.len(), 1);
        assert!(library.tasks.is_running(Kind::Writing));
        assert!(library.writing(Msg::Read).is_empty(), "one reading at a time");
        drop(library.writing(Msg::Done(Ok(read(&library, "bakery")))));
        assert!(!library.tasks.is_running(Kind::Writing));
        let notice = library.notice.as_deref().unwrap_or_default();
        assert_eq!(notice, "1 photo has words in them. Search with text:word.");
        assert_eq!(library.catalog.entries()[0].writing, ["bakery"]);
        assert!(library.writing(Msg::Read).is_empty(), "nothing left to read");
        assert_eq!(library.notice.as_deref(), Some("Every photo has been read."));
    }

    #[test]
    fn failures_are_said_and_late_answers_dropped() {
        let mut library = library(&["a.jpg"]);
        drop(library.writing(Msg::Done(Err("late".into()))));
        assert_eq!(library.notice, None, "not asked for");
        library.tasks.start(Kind::Writing, 0);
        drop(library.writing(Msg::Done(Err("no model".into()))));
        assert_eq!(library.notice.as_deref(), Some("no model"));
        assert!(Library::default().writing(Msg::Read).is_empty(), "no library open");
    }
}
