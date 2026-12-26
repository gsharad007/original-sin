//! Other words for keywords, so that a search for one finds the other.

use std::collections::{BTreeMap, BTreeSet};

use super::Albums;
use crate::meta::Tag;

impl Albums {
    /// The other words for a keyword, in order.
    pub fn synonyms_of(&self, tag: &Tag) -> impl Iterator<Item = &str> {
        self.synonyms.get(tag.as_str()).into_iter().flatten().map(String::as_str)
    }

    /// Sets the other words for a keyword from what was typed, one after
    /// another with commas between; none takes them all away. Whether that
    /// changed anything.
    pub fn set_synonyms(&mut self, tag: &Tag, typed: &str) -> bool {
        let words = typed.split(',').map(str::trim).filter(|word| !word.is_empty());
        let words: BTreeSet<String> = words.map(str::to_owned).collect();
        let before = if words.is_empty() {
            self.synonyms.remove(tag.as_str())
        } else {
            self.synonyms.insert(tag.as_str().to_owned(), words.clone())
        };
        before.unwrap_or_default() != words
    }

    pub(super) fn merge_synonyms(&mut self, others: BTreeMap<String, BTreeSet<String>>) {
        for (keyword, words) in others {
            self.synonyms.entry(keyword).or_default().extend(words);
        }
    }

    /// The other words for a keyword, and for those within it, follow it to
    /// its new name.
    pub fn rename_keyword(&mut self, from: &Tag, to: &Tag) {
        for (keyword, words) in std::mem::take(&mut self.synonyms) {
            let renamed = Tag::parse(&keyword).and_then(|tag| tag.renamed(from, to));
            let keyword = renamed.map_or(keyword, |tag| tag.as_str().to_owned());
            self.synonyms.entry(keyword).or_default().extend(words);
        }
    }

    /// The keywords that a word, or part of one, is another word for.
    pub(crate) fn meant_by(&self, word: &str) -> impl Iterator<Item = Tag> {
        let means = move |words: &BTreeSet<String>| {
            words.iter().any(|other| other.to_lowercase().contains(word))
        };
        let keywords = self.synonyms.iter().filter(move |(_, words)| means(words));
        keywords.filter_map(|(keyword, _)| Tag::parse(keyword))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(name: &str) -> Tag {
        Tag::parse(name).expect("tag")
    }

    #[test]
    fn other_words_are_set_found_followed_and_taken_away() {
        let mut albums = Albums::default();
        assert!(albums.set_synonyms(&tag("Sea"), " ocean, Coast ,,"));
        assert!(!albums.set_synonyms(&tag("Sea"), "Coast, ocean"), "the same again");
        assert_eq!(albums.synonyms_of(&tag("Sea")).collect::<Vec<_>>(), ["Coast", "ocean"]);
        assert_eq!(albums.meant_by("coast").collect::<Vec<_>>(), [tag("Sea")]);
        assert_eq!(albums.meant_by("hill").count(), 0);
        albums.rename_keyword(&tag("Sea"), &tag("Water"));
        albums.rename_keyword(&tag("Sea"), &tag("Other"));
        albums.rename_keyword(&tag("Water"), &tag("Places/Sea"));
        assert_eq!(Albums::from_json(&albums.to_json()), albums);
        assert!(albums.set_synonyms(&tag("Places/Sea"), " "));
        assert_eq!(albums, Albums::default());
        assert!(!albums.to_json().contains("synonyms"), "nothing kept for nothing");
    }

    #[test]
    fn two_copies_of_the_other_words_become_one() {
        let (mut mine, mut theirs) = (Albums::default(), Albums::default());
        mine.set_synonyms(&tag("Sea"), "ocean");
        theirs.set_synonyms(&tag("Sea"), "coast");
        mine.merge(theirs);
        assert_eq!(mine.synonyms_of(&tag("Sea")).collect::<Vec<_>>(), ["coast", "ocean"]);
    }
}
