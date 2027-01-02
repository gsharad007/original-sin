//! Albums within albums, told by their names: `Holidays/Rome` is in
//! `Holidays`, which need not hold photos of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::Albums;

/// The names from an album outwards: `Holidays/Rome`, then `Holidays`.
fn and_outer(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |name| Some(name.rsplit_once('/')?.0))
}

/// Whether an album is `outer`, or in it.
pub(super) fn is_within(name: &str, outer: &str) -> bool {
    name.strip_prefix(outer).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A name as typed, its parts trimmed and the empty ones left out.
pub(super) fn tidy(name: &str) -> String {
    let parts: Vec<&str> = name.split('/').map(str::trim).filter(|part| !part.is_empty()).collect();
    parts.join("/")
}

impl Albums {
    /// The photos in an album and in those within it, relative to the
    /// library.
    #[must_use]
    pub fn members_within(&self, name: &str) -> BTreeSet<PathBuf> {
        let within = self.photos.iter().filter(|(album, _)| is_within(album, name));
        within.flat_map(|(_, members)| members.iter()).map(PathBuf::from).collect()
    }

    /// Deletes an album and those within it; their photos stay in the
    /// library.
    pub fn delete(&mut self, name: &str) {
        self.photos.retain(|album, _| !is_within(album, name));
    }

    /// Renames an album, and with it those within it: each album's old and
    /// new name. None if the new name is blank, or an album has it already.
    pub fn rename(&mut self, from: &str, to: &str) -> Option<Vec<(String, String)>> {
        let to = tidy(to);
        let renamed = self.renamed(from, &to);
        let old: BTreeSet<&String> = renamed.iter().map(|(old, _)| old).collect();
        let taken = |new: &String| self.photos.contains_key(new) && !old.contains(new);
        if to.is_empty() || renamed.is_empty() || renamed.iter().any(|(_, new)| taken(new)) {
            return None;
        }
        let members: Vec<_> = renamed.iter().map(|(old, _)| self.photos.remove(old)).collect();
        let named = renamed.iter().map(|(_, new)| new.clone());
        self.photos.extend(named.zip(members.into_iter().map(Option::unwrap_or_default)));
        Some(renamed)
    }

    /// The album and those within it, each with its name once `from` is
    /// called `to`.
    fn renamed(&self, from: &str, to: &str) -> Vec<(String, String)> {
        let within = self.names().filter(|album| is_within(album, from));
        let renamed =
            |album: &str| Some((album.to_owned(), format!("{to}{}", album.strip_prefix(from)?)));
        within.filter_map(renamed).collect()
    }

    /// Each album, and each it is in, with how many photos are in it and in
    /// those within it.
    pub(crate) fn counted(&self) -> Vec<(String, usize)> {
        let mut within: BTreeMap<Vec<&str>, Vec<&BTreeSet<String>>> = BTreeMap::new();
        for (album, members) in &self.photos {
            let names = and_outer(album).map(|outer| outer.split('/').collect());
            names.for_each(|name| within.entry(name).or_default().push(members));
        }
        within.into_iter().map(|(name, all)| (name.join("/"), distinct(&all))).collect()
    }
}

/// How many photos these albums hold between them.
fn distinct(albums: &[&BTreeSet<String>]) -> usize {
    match albums {
        [only] => only.len(),
        all => all.iter().copied().flatten().collect::<BTreeSet<_>>().len(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn albums() -> Albums {
        let mut albums = Albums::default();
        for (name, photo) in [
            ("Holidays/Rome", "a.jpg"),
            ("Holidays/Oslo", "a.jpg"),
            ("Holidays/Oslo", "b.jpg"),
            ("Holidays 2020", "c.jpg"),
            ("Rome", "d.jpg"),
        ] {
            albums.add(name, [Path::new(photo)]);
        }
        albums
    }

    fn rows(albums: &Albums) -> Vec<String> {
        albums.counted().into_iter().map(|(name, count)| format!("{name} {count}")).collect()
    }

    #[test]
    fn an_album_counts_and_holds_each_photo_within_it_once() {
        let expected = ["Holidays 2", "Holidays/Oslo 2", "Holidays/Rome 1", "Holidays 2020 1"];
        assert_eq!(rows(&albums()), [&expected[..], &["Rome 1"]].concat());
        let within = albums().members_within("Holidays");
        assert_eq!(within, ["a.jpg", "b.jpg"].map(PathBuf::from).into());
        assert!(albums().members_within("Hol").is_empty());
    }

    #[test]
    fn renaming_an_album_takes_those_within_it_along() {
        let mut albums = albums();
        let renamed = albums.rename("Holidays", " Away / Far ").expect("renamed");
        assert_eq!(renamed.len(), 2);
        assert_eq!(renamed[1], ("Holidays/Rome".to_owned(), "Away/Far/Rome".to_owned()));
        assert_eq!(albums.members_within("Away").len(), 2);
        assert!(albums.rename("Away/Far", "Away/Far/Off").is_some(), "into itself");
        assert_eq!(albums.members_within("Away/Far/Off").len(), 2);
    }

    #[test]
    fn a_name_that_is_blank_taken_or_nowhere_changes_nothing() {
        let mut albums = albums();
        for (from, to) in [("Rome", " / "), ("Rome", "Holidays/Rome"), ("Paris", "Oslo")] {
            assert_eq!(albums.rename(from, to), None, "{from} to {to}");
        }
        assert_eq!(albums.rename("Holidays/Rome", "Rome"), None);
        assert!(albums.rename("Rome", "Rome").is_some(), "its own name");
        assert_eq!(albums, self::albums());
    }

    #[test]
    fn deleting_an_album_deletes_those_within_it() {
        let mut albums = albums();
        albums.delete("Holidays");
        assert_eq!(rows(&albums), ["Holidays 2020 1", "Rome 1"]);
    }
}
