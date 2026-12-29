//! The library as the devices at home are shown it.

use std::collections::HashMap;
use std::path::PathBuf;

use sin_catalog::question::{self, Known};
use sin_catalog::{Catalog, Collection, Entry, Overview, Query, Question, Sort, SortKey};
use sin_core::ContentHash;
use time::Date;

/// A library as it was a moment ago.
#[derive(Clone, Debug)]
pub struct Library {
    /// The folder it is.
    pub root: PathBuf,
    /// Its photos.
    pub catalog: Catalog,
    /// How many there are of what.
    pub overview: Overview,
    /// The day it is, for `last summer`.
    pub today: Date,
    /// Where small pictures of the photos are kept.
    pub cache: Option<PathBuf>,
}

impl Default for Library {
    /// None at all, as before one is opened.
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            catalog: Catalog::default(),
            overview: Overview::default(),
            today: Date::MIN,
            cache: None,
        }
    }
}

/// What a photo is asked for by: the start of its contents' hash, which
/// tells nothing of where it is and is the same after it is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Id(u64);

impl From<ContentHash> for Id {
    fn from(content: ContentHash) -> Self {
        let first = content.as_bytes().first_chunk().copied();
        Self(u64::from_be_bytes(first.unwrap_or_default()))
    }
}

impl Id {
    fn parse(text: &str) -> Option<Self> {
        let whole = text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
        whole.then(|| u64::from_str_radix(text, 16).ok()).flatten().map(Self)
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// What the photos asked for are, and what is said of them.
pub(crate) struct Chosen {
    pub(crate) photos: Vec<usize>,
    /// What a question is answered with, if words answer it.
    pub(crate) answer: Option<String>,
}

/// The library, with its photos found by what they are asked for by.
pub(crate) struct Shown {
    pub(crate) library: Library,
    by_id: HashMap<Id, usize>,
}

impl From<Library> for Shown {
    fn from(library: Library) -> Self {
        let photos = library.catalog.entries().iter().enumerate();
        let photos = photos.filter(|(_, entry)| is_shown(entry));
        let by_id = photos.map(|(at, entry)| (entry.facts.content.into(), at)).collect();
        Self { library, by_id }
    }
}

/// Whether the devices are shown this: not what is to be thrown away, nor
/// copies that are only other edits.
fn is_shown(entry: &Entry) -> bool {
    !entry.is_rejected() && !entry.is_trashed() && !entry.is_copy()
}

impl Shown {
    /// The photo asked for by this text.
    pub(crate) fn find(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(&Id::parse(id)?).and_then(|&at| self.library.catalog.get(at))
    }

    pub(crate) fn has(&self, content: ContentHash) -> bool {
        let found = self.find(&Id::from(content).to_string());
        found.is_some_and(|entry| entry.facts.content == content)
    }

    /// The photos of a collection that have the words asked for, or that a
    /// question in plain words is about, the newest first.
    pub(crate) fn choose(&self, collection: &Collection, words: &str) -> Chosen {
        let question = self.read(words);
        let sure = question.as_ref().filter(|question| question.sure);
        let search = sure.map_or(words, |question| &question.search);
        let photos = self.select(collection, search);
        let loose = question.filter(|question| question.sure || photos.is_empty());
        loose.map_or(Chosen { photos, answer: None }, |question| self.answer(collection, &question))
    }

    fn read(&self, words: &str) -> Option<Question> {
        let Library { today, overview, catalog, .. } = &self.library;
        let albums = &catalog.albums;
        question::read(words, &Known { today: *today, overview, albums, describing: false })
    }

    fn answer(&self, collection: &Collection, question: &Question) -> Chosen {
        let photos = self.select(collection, &question.search);
        let answer = question.answer(&self.library.catalog, &photos);
        Chosen { photos, answer }
    }

    fn select(&self, collection: &Collection, search: &str) -> Vec<usize> {
        let catalog = &self.library.catalog;
        let newest = Sort { key: SortKey::Date, descending: true };
        let mut photos = catalog.select(collection, &Query::parse(search), newest);
        photos.retain(|&at| catalog.get(at).is_some_and(is_shown));
        catalog.stacks().hide(&mut photos);
        photos
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::Flag;

    use super::*;
    use crate::tests::{library, photo};

    fn names(shown: &Shown, chosen: &Chosen) -> Vec<String> {
        let entries = chosen.photos.iter().filter_map(|&at| shown.library.catalog.get(at));
        entries.map(Entry::name).collect()
    }

    #[test]
    fn photos_to_be_thrown_away_and_other_edits_are_not_shown() {
        let mut library = library();
        let mut bad = photo("bad.jpg", 9);
        bad.meta.flag = Flag::Rejected;
        let _bad = library.catalog.add(bad);
        let _thrown = library.catalog.add(photo(".trashed-1700000000-c.jpg", 8));
        let _copy = library.catalog.add_copy(0);
        let shown = Shown::from(library);
        assert_eq!(names(&shown, &shown.choose(&Collection::All, "")), ["beach.jpg", "ada.jpg"]);
        assert!(shown.find(&Id::from(ContentHash::from_bytes([9; 32])).to_string()).is_none());
        assert!(shown.find(&Id::from(ContentHash::from_bytes([8; 32])).to_string()).is_none());
    }

    #[test]
    fn a_photo_is_found_by_its_contents_and_nothing_else() {
        let shown = Shown::from(library());
        assert_eq!(shown.find("0101010101010101").expect("found").name(), "ada.jpg");
        for odd in ["", "ada.jpg", "../../etc/passwd", "+101010101010101", "0303030303030303"] {
            assert!(shown.find(odd).is_none(), "{odd}");
        }
        let mut near = [1; 32];
        assert!(shown.has(ContentHash::from_bytes(near)));
        near[31] = 7;
        assert!(!shown.has(ContentHash::from_bytes(near)), "only the start is the same");
    }

    #[test]
    fn plain_words_and_filters_find_photos_and_questions_are_answered() {
        let shown = Shown::from(library());
        let find = |words: &str| names(&shown, &shown.choose(&Collection::All, words));
        assert_eq!(find("ada"), ["ada.jpg"]);
        assert_eq!(find("is:fav"), ["beach.jpg"]);
        assert_eq!(find("photos of Ada"), ["ada.jpg"], "read as a question");
        let counted = shown.choose(&Collection::All, "how many photos of Ada are there?");
        assert!(counted.answer.is_some_and(|answer| answer.contains('1')));
        assert_eq!(find("nothing like it"), Vec::<String>::new());
    }
}
