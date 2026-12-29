use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sin_core::{ContentHash, Extras, Gains};

use crate::albums::Albums;
use crate::entry::Entry;
use crate::likeness::Likeness;
use crate::meta::Tag;
use crate::when::When;

mod counts;

mod edit;

mod found;
use found::Found;

mod learn;

mod overview;
pub use overview::{Country, Overview, Year};

mod thrown;

mod alike;
mod copies;
mod select;

mod spares;

/// Map bounds in degrees: south, west, north, east.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// The southern edge.
    pub south: f64,
    /// The western edge.
    pub west: f64,
    /// The northern edge.
    pub north: f64,
    /// The eastern edge, which may be west of the western one when the bounds
    /// cross the 180th meridian.
    pub east: f64,
}

impl Bounds {
    /// Whether the point lies within the bounds, edges included.
    #[must_use]
    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let across = if self.west <= self.east {
            (self.west..=self.east).contains(&longitude)
        } else {
            longitude >= self.west || longitude <= self.east
        };
        (self.south..=self.north).contains(&latitude) && across
    }
}

/// What the sidebar can show.
#[derive(Clone, Debug, PartialEq)]
pub enum Collection {
    /// Every photo.
    All,
    /// Photos marked favourite.
    Favorites,
    /// Photos flagged as picks.
    Picked,
    /// Photos flagged as rejects.
    Rejected,
    /// Photos a phone threw away, but whose files are still here.
    Trashed,
    /// Photos taken in this year.
    Year(i32),
    /// Photos taken in this year and month, from 1 to 12.
    Month(i32, u8),
    /// Photos the user said this of, and no more, of when they were taken.
    Roughly(When),
    /// Photos whose date is not known.
    Undated,
    /// Photos in this folder or below it, relative to the library.
    Folder(PathBuf),
    /// The photos of the album of this name.
    Album(String),
    /// The photos the saved search of this name finds.
    Search(String),
    /// Photos with this keyword, or one nested in it.
    Tag(Tag),
    /// Photos with no keywords.
    Untagged,
    /// Photos of the person of this name.
    Person(String),
    /// Photos a model named as showing this.
    Thing(String),
    /// Photos taken by this camera.
    Camera(String),
    /// Photos taken in this country.
    Country(String),
    /// Photos taken in this town, of this country.
    Town(String, String),
    /// Photos whose place is not known.
    Unplaced,
    /// Photos taken within these bounds on the map.
    Area(Bounds),
    /// Photos taken on this month, from 1 to 12, and day, in any year.
    OnThisDay(u8, u8),
    /// Photos taken from the first second to the last, as an event found.
    Event(i64, i64),
    /// Photos that look alike, taken close together, each group kept
    /// together.
    Duplicates,
    /// Photos that look blurry.
    Blurry,
    /// Photos where someone's eyes look shut.
    ClosedEyes,
    /// Photos taken in quick runs, each run kept together.
    Bursts,
    /// Just these photos, relative to the library.
    Paths(Vec<PathBuf>),
}

/// What photos are sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    /// When they were taken.
    #[default]
    Date,
    /// Their file names.
    Name,
    /// Their stars.
    Rating,
    /// How many bytes their files hold.
    Size,
    /// The folders they are in.
    Folder,
}

impl SortKey {
    /// Every sort key, in the order a menu shows them.
    pub const ALL: [Self; 5] = [Self::Date, Self::Name, Self::Rating, Self::Size, Self::Folder];
}

/// How photos are sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// What they are sorted by.
    pub key: SortKey,
    /// Whether the largest or latest come first.
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self { key: SortKey::Date, descending: true }
    }
}

/// Every photo in the library, with what is kept about it, sorted by when it
/// was taken.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    entries: Vec<Entry>,
    by_path: HashMap<PathBuf, usize>,
    /// Where the virtual copies of each photo that has any are.
    copies: HashMap<PathBuf, Vec<usize>>,
    /// Photos a model judged near-duplicates, by content, as
    /// [`Self::liken`] found them; nothing until it has been asked.
    likened: Option<Vec<(ContentHash, ContentHash)>>,
    /// The hash of the picture of each photo compared with a copy, by
    /// content.
    pictures: HashMap<ContentHash, ContentHash>,
    /// How alike photos must be to be among the copies.
    likeness: Likeness,
    /// What was found among the photos since they last changed.
    found: Found,
    /// The albums and saved searches.
    pub albums: Albums,
}

impl Catalog {
    /// A catalog of these photos and albums.
    #[must_use]
    pub fn new(entries: Vec<Entry>, albums: Albums) -> Self {
        let mut catalog = Self { entries, albums, ..Self::default() };
        catalog.sort();
        catalog
    }

    /// Every photo, virtual copies too, in the catalog's order.
    pub const fn entries(&self) -> &[Entry] {
        self.entries.as_slice()
    }

    /// How many photos there are, virtual copies too.
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no photos.
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Each file once: the photos, without their virtual copies, for work
    /// that reads the files.
    pub fn files(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| !entry.is_copy())
    }

    /// The photo at this place in the catalog's order.
    pub fn get(&self, at: usize) -> Option<&Entry> {
        self.entries.get(at)
    }

    /// The photo at `path` itself, never one of its virtual copies.
    pub fn find(&self, path: &Path) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// The photo at `path` or, for a `copy` above 0, that virtual copy of it.
    pub fn find_copy(&self, path: &Path, copy: u16) -> Option<usize> {
        if copy == 0 {
            return self.find(path);
        }
        let is_it = |at: &usize| self.entries.get(*at).is_some_and(|entry| entry.copy == copy);
        self.copies.get(path)?.iter().copied().find(is_it)
    }

    /// Takes in what a Takeout says of photos, the albums included.
    pub fn gain(&mut self, gains: &Gains) {
        self.albums.gain(gains);
        for (photo, extras) in gains {
            self.tell(photo, extras);
        }
        self.forget_found();
    }

    fn tell(&mut self, photo: &Path, extras: &Extras) {
        if let Some(entry) = self.find(photo).and_then(|at| self.entries.get_mut(at)) {
            entry.meta.gain(extras);
        }
    }

    /// The photo a virtual copy was made from, or the photo itself.
    pub fn original_of(&self, at: usize) -> Option<usize> {
        self.entries.get(at).and_then(|entry| self.find(entry.path()))
    }

    /// Gives a photo its new path after a move or rename, in its albums and
    /// its virtual copies too. It keeps its place, so positions held elsewhere stay right.
    /// Returns its position, or nothing when the old path is unknown or the
    /// new one taken.
    pub fn relocate(&mut self, from: &Path, to: PathBuf) -> Option<usize> {
        if self.by_path.contains_key(&to) {
            return None;
        }
        let at = self.by_path.remove(from)?;
        let was_trashed = self.get(at).is_some_and(Entry::is_trashed);
        self.albums.relocate(from, &to);
        let copies = self.copies.remove(from).unwrap_or_default();
        for &at in copies.iter().chain([&at]) {
            self.entries.get_mut(at)?.facts.path.clone_from(&to);
        }
        self.copies.insert(to.clone(), copies);
        self.by_path.insert(to, at);
        self.found.stacks.take();
        if self.get(at).is_some_and(Entry::is_trashed) != was_trashed {
            self.forget_found();
        }
        Some(at)
    }

    /// Adds a new photo, such as a collage just made, at the end so that
    /// positions held elsewhere stay right. Returns its position, or nothing
    /// when its path is already in the catalog.
    pub fn add(&mut self, entry: Entry) -> Option<usize> {
        if self.by_path.contains_key(entry.path()) {
            return None;
        }
        let at = self.entries.len();
        self.by_path.insert(entry.facts.path.clone(), at);
        self.entries.push(entry);
        self.forget_found();
        Some(at)
    }

    /// Makes a virtual copy of the photo at `at`, with the same edits and
    /// details, numbered after its file's other copies and added at the
    /// end. Returns its position.
    pub fn add_copy(&mut self, at: usize) -> Option<usize> {
        let entry = self.entries.get(at)?;
        let others = self.copies.entry(entry.facts.path.clone()).or_default();
        let numbers = others.iter().filter_map(|&at| Some(self.entries.get(at)?.copy));
        let copy = numbers.max().unwrap_or(0).checked_add(1)?;
        let copied = entry.copied(copy, entry.meta.clone());
        let place = self.entries.len();
        others.push(place);
        self.entries.push(copied);
        self.forget_found();
        Some(place)
    }

    /// Takes out the entries `gone` picks, keeping the rest in order.
    fn take_out(&mut self, gone: impl Fn(&Entry) -> bool) -> Vec<Entry> {
        let (removed, kept): (Vec<Entry>, Vec<Entry>) =
            std::mem::take(&mut self.entries).into_iter().partition(|e| gone(e));
        self.entries = kept;
        self.reindex();
        removed
    }

    /// Takes virtual copies out, each named by its file and number, and
    /// gives them back as [`Self::remove`] does. The photos themselves,
    /// and their albums, stay.
    pub fn remove_copies(&mut self, copies: &[(PathBuf, u16)]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<(&Path, u16)> = copies
            .iter()
            .filter(|(_, copy)| *copy > 0)
            .map(|(path, copy)| (path.as_path(), *copy))
            .collect();
        let removed = self.take_out(|e| gone.contains(&(e.path(), e.copy)));
        removed.into_iter().map(|entry| (entry, Vec::new())).collect()
    }

    /// Takes photos out of the catalog and their albums, as when they go to
    /// the trash, and gives back each with the albums it was in. Positions
    /// of the photos after them change.
    pub fn remove(&mut self, paths: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<&PathBuf> = paths.iter().collect();
        let removed = self.take_out(|e| gone.contains(&e.facts.path));
        let with_albums = |entry: Entry| {
            let albums = self.albums.forget(entry.path());
            (entry, albums)
        };
        removed.into_iter().map(with_albums).collect()
    }

    /// Puts back photos [`Self::remove`] took out, in their albums again.
    pub fn restore(&mut self, removed: Vec<(Entry, Vec<String>)>) {
        for (entry, albums) in removed {
            for album in &albums {
                self.albums.add(album, [entry.path()]);
            }
            self.entries.push(entry);
        }
        self.sort();
    }

    /// Oldest first, then by path, each photo before its virtual copies,
    /// as the catalog keeps them.
    fn sort(&mut self) {
        self.entries.sort_by(|a, b| {
            let by_path = a.moment().cmp(&b.moment()).then_with(|| a.path().cmp(b.path()));
            by_path.then(a.copy.cmp(&b.copy))
        });
        self.reindex();
    }

    /// Finds each photo by its path; virtual copies share their photo's.
    fn reindex(&mut self) {
        let photos = self.entries.iter().enumerate().filter(|(_, e)| !e.is_copy());
        self.by_path = photos.map(|(at, e)| (e.facts.path.clone(), at)).collect();
        self.copies.clear();
        for (at, copy) in self.entries.iter().enumerate().filter(|(_, e)| e.is_copy()) {
            self.copies.entry(copy.facts.path.clone()).or_default().push(at);
        }
        self.forget_found();
    }
}

/// Puts the members of each group next to each other, the groups in
/// their own order, each keeping the order chosen within it.
/// Puts each group's photos next to each other, in the group's own order
/// if it is `ranked`.
fn keep_groups_together(chosen: &mut [usize], groups: &[Vec<usize>], ranked: bool) {
    let places = groups.iter().enumerate().flat_map(|(group, members)| {
        let place = move |place: usize| if ranked { place } else { 0 };
        members.iter().enumerate().map(move |(at, &member)| (member, (group, place(at))))
    });
    let places: HashMap<usize, (usize, usize)> = places.collect();
    chosen.sort_by_key(|at| places.get(at).copied());
}

#[cfg(test)]
mod tests;
