use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sin_core::Gains;

mod nested;
mod relatives;
mod synonyms;

pub(crate) use relatives::Relation;
pub use relatives::Relatives;

/// Albums and saved searches. Stored in the library as JSON, so they travel
/// with the photos. Paths are relative to the library and use `/`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Albums {
    #[serde(default, rename = "albums")]
    photos: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    searches: BTreeMap<String, String>,
    /// Other words for keywords, by keyword.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    synonyms: BTreeMap<String, BTreeSet<String>>,
    /// When people were born, and whose children they are.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    people: BTreeMap<String, relatives::Someone>,
}

pub(crate) fn key_of(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

impl Albums {
    /// The albums and searches written as JSON; none if the text is not that.
    #[must_use]
    pub fn from_json(text: &str) -> Self {
        Self::read(text).unwrap_or_default()
    }

    /// The albums the text holds, or nothing when it cannot be read.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// The albums and searches as JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// How an album names a photo at this path in the library.
    #[must_use]
    pub fn key(path: &Path) -> String {
        key_of(path)
    }

    /// Each album's name, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.photos.keys().map(String::as_str)
    }

    /// Takes in another copy of the albums, such as one a sync service kept
    /// when two computers changed them at once: every album has the photos
    /// of both, and a saved search both have keeps this copy's words.
    pub fn merge(&mut self, other: Self) {
        for (name, members) in other.photos {
            self.photos.entry(name).or_default().extend(members);
        }
        let kept = std::mem::replace(&mut self.searches, other.searches);
        self.searches.extend(kept);
        self.merge_synonyms(other.synonyms);
        self.merge_people(other.people);
    }

    /// Adds each photo to the albums a Takeout says it is in.
    pub fn gain(&mut self, gains: &Gains) {
        for (photo, extras) in gains {
            self.put_in(photo, &extras.albums);
        }
    }

    fn put_in(&mut self, photo: &Path, albums: &BTreeSet<String>) {
        for album in albums {
            self.add(album, [photo]);
        }
    }

    /// How many photos the album holds.
    pub fn count(&self, name: &str) -> usize {
        self.photos.get(name).map_or(0, BTreeSet::len)
    }

    /// Whether the album holds the photo at `path`.
    #[must_use]
    pub fn contains(&self, name: &str, path: &Path) -> bool {
        self.photos.get(name).is_some_and(|members| members.contains(&key_of(path)))
    }

    /// The names of the albums that hold the photo at `path`.
    #[must_use]
    pub fn albums_of(&self, path: &Path) -> Vec<&str> {
        let key = key_of(path);
        self.photos.iter().filter(|(_, m)| m.contains(&key)).map(|(n, _)| n.as_str()).collect()
    }

    /// The photos the album holds, relative to the library.
    pub fn members(&self, name: &str) -> Vec<PathBuf> {
        self.photos.get(name).map_or_else(Vec::new, |m| m.iter().map(PathBuf::from).collect())
    }

    /// Creates the album if needed, then adds the paths. Returns false for a blank name.
    pub fn add<'a>(&mut self, name: &str, paths: impl IntoIterator<Item = &'a Path>) -> bool {
        let name = nested::tidy(name);
        if name.is_empty() {
            return false;
        }
        let members = self.photos.entry(name).or_default();
        members.extend(paths.into_iter().map(key_of));
        true
    }

    /// Takes the photos out of the album, and out of those within it.
    pub fn remove<'a>(&mut self, name: &str, paths: impl IntoIterator<Item = &'a Path>) {
        let keys: BTreeSet<String> = paths.into_iter().map(key_of).collect();
        for (_, members) in
            self.photos.iter_mut().filter(|(album, _)| nested::is_within(album, name))
        {
            members.retain(|member| !keys.contains(member));
        }
    }

    /// Follows a photo to its new path in every album it is in. Returns
    /// whether any album held it.
    pub fn relocate(&mut self, from: &Path, to: &Path) -> bool {
        let (from, to) = (key_of(from), key_of(to));
        let mut held = false;
        for members in self.photos.values_mut().filter(|members| members.contains(&from)) {
            members.remove(&from);
            members.insert(to.clone());
            held = true;
        }
        held
    }

    /// Takes a photo out of every album, returning the albums it was in.
    pub fn forget(&mut self, path: &Path) -> Vec<String> {
        let key = key_of(path);
        let held = self
            .photos
            .iter_mut()
            .filter_map(|(name, members)| members.remove(&key).then(|| name.clone()));
        held.collect()
    }

    /// Each saved search: its name and its words.
    pub fn searches(&self) -> impl Iterator<Item = (&str, &str)> {
        self.searches.iter().map(|(name, query)| (name.as_str(), query.as_str()))
    }

    /// The words of the saved search of this name.
    pub fn search(&self, name: &str) -> Option<&str> {
        self.searches.get(name).map(String::as_str)
    }

    /// Saves a search under a name, replacing one of that name; false if
    /// either is blank.
    pub fn save_search(&mut self, name: &str, query: &str) -> bool {
        let (name, query) = (name.trim(), query.trim());
        let valid = !name.is_empty() && !query.is_empty();
        if valid {
            self.searches.insert(name.to_owned(), query.to_owned());
        }
        valid
    }

    /// Forgets the saved search of this name.
    pub fn forget_search(&mut self, name: &str) {
        self.searches.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_copies_of_the_albums_merge_without_losing_either() {
        let mut ours = Albums::default();
        ours.add("Trip", [Path::new("a.jpg")]);
        ours.save_search("Red", "red");
        let mut theirs = Albums::default();
        theirs.add("Trip", [Path::new("b.jpg")]);
        theirs.add("Party", [Path::new("c.jpg")]);
        theirs.save_search("Red", "crimson");
        theirs.save_search("Blue", "blue");
        ours.merge(theirs);
        assert_eq!(ours.members("Trip"), [PathBuf::from("a.jpg"), PathBuf::from("b.jpg")]);
        assert_eq!(ours.names().collect::<Vec<_>>(), ["Party", "Trip"]);
        assert_eq!((ours.search("Red"), ours.search("Blue")), (Some("red"), Some("blue")));
    }

    #[test]
    fn moved_and_binned_photos_follow_or_leave_their_albums() {
        let mut albums = Albums::default();
        albums.add("Trip", [Path::new("a.jpg"), Path::new("b.jpg")]);
        albums.add("Best", [Path::new("a.jpg")]);
        assert!(albums.relocate(Path::new("a.jpg"), Path::new("2024/a.jpg")));
        assert!(!albums.relocate(Path::new("c.jpg"), Path::new("d.jpg")));
        assert_eq!(albums.albums_of(Path::new("2024/a.jpg")), ["Best", "Trip"]);
        assert_eq!(albums.albums_of(Path::new("a.jpg")), Vec::<&str>::new());
        assert_eq!(albums.forget(Path::new("2024/a.jpg")), ["Best", "Trip"]);
        assert_eq!(albums.count("Best"), 0);
        assert_eq!(albums.members("Trip"), [PathBuf::from("b.jpg")]);
    }

    #[test]
    fn albums_remember_members_across_json() {
        let mut albums = Albums::default();
        assert!(albums.add(" Trip ", [Path::new("2024/a.jpg"), Path::new("2024/b.jpg")]));
        assert!(!albums.add("  ", [Path::new("x.jpg")]));
        assert!(albums.save_search("Best", "rating>=4"));
        assert!(!albums.save_search("Empty", " "));
        let back = Albums::from_json(&albums.to_json());
        assert_eq!(back, albums);
        assert!(back.contains("Trip", Path::new("2024/a.jpg")));
        assert_eq!(back.albums_of(Path::new("2024/b.jpg")), ["Trip"]);
        assert_eq!(back.count("Trip"), 2);
        assert_eq!(back.search("Best"), Some("rating>=4"));
        assert_eq!(back.searches().count(), 1);
    }

    #[test]
    fn members_can_be_removed_and_albums_renamed_or_deleted() {
        let mut albums = Albums::default();
        albums.add("A", [Path::new("x.jpg"), Path::new("y.jpg")]);
        albums.add("B", [Path::new("z.jpg")]);
        albums.remove("A", [Path::new("x.jpg")]);
        assert_eq!(albums.members("A"), [PathBuf::from("y.jpg")]);
        assert_eq!(albums.rename("A", "B"), None);
        assert_eq!(albums.rename("A", " "), None);
        assert_eq!(albums.rename("missing", "C"), None);
        assert!(albums.rename("A", "C").is_some());
        albums.delete("B");
        albums.forget_search("nothing");
        assert_eq!(albums.names().collect::<Vec<_>>(), ["C"]);
        assert_eq!(albums.count("missing"), 0);
        assert_eq!(albums.members("missing"), Vec::<PathBuf>::new());
    }

    #[test]
    fn broken_json_gives_no_albums() {
        assert_eq!(Albums::from_json("not json"), Albums::default());
        assert_eq!(Albums::from_json("{}"), Albums::default());
    }
}
