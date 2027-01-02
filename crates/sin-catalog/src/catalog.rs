use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use rayon::slice::ParallelSliceMut as _;
use sin_core::{ContentHash, Extras, Gains};

use crate::albums::Albums;
use crate::entry::Entry;
use crate::held::Held;
use crate::likeness::Likeness;
use crate::meta::{Meta, Tag};
use crate::when::When;

mod counts;

mod edit;

mod found;
mod holds;
mod moved;
use found::Found;
pub use moved::Relocated;

mod learn;

mod overview;
pub use overview::{Country, Overview, Year};

mod paths;
use paths::Paths;

mod thrown;

mod alike;
mod changed;
mod copies;
mod folders;
mod select;

mod spans;
mod spares;

mod words;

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
    paths: Paths,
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
        catalog.share_blanks();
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
        self.paths.photo(path)
    }

    /// The photo at `path` or, for a `copy` above 0, that virtual copy of it.
    pub fn find_copy(&self, path: &Path, copy: u16) -> Option<usize> {
        if copy == 0 {
            return self.find(path);
        }
        let is_it = |at: &usize| self.entries.get(*at).is_some_and(|entry| entry.copy == copy);
        self.paths.copies(path).iter().copied().find(is_it)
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

    /// Adds a new photo, such as a collage just made, at the end so that
    /// positions held elsewhere stay right. Returns its position, or nothing
    /// when its path is already in the catalog.
    pub fn add(&mut self, entry: Entry) -> Option<usize> {
        if self.find(entry.path()).is_some() {
            return None;
        }
        let at = self.push(entry);
        self.forget_found();
        Some(at)
    }

    /// Makes a virtual copy of the photo at `at`, with the same edits and
    /// details, numbered after its file's other copies and added at the
    /// end. Returns its position.
    pub fn add_copy(&mut self, at: usize) -> Option<usize> {
        let entry = self.entries.get(at)?;
        let others = self.paths.copies(entry.path()).iter();
        let numbers = others.filter_map(|&at| Some(self.entries.get(at)?.copy));
        let copy = numbers.max().unwrap_or(0).checked_add(1)?;
        let place = self.push(entry.copied(copy, entry.meta.clone()));
        self.found.forget_events();
        Some(place)
    }

    /// Puts it at the end, and says where that is.
    fn push(&mut self, entry: Entry) -> usize {
        let at = self.entries.len();
        self.paths.note(&entry, at);
        self.entries.push(entry);
        at
    }

    /// Takes out the photos at these places, in their order, keeping the
    /// rest in order.
    fn take_out(&mut self, gone: BTreeSet<usize>) -> Vec<Entry> {
        let gone: Vec<usize> = gone.into_iter().collect();
        let Some(&first) = gone.first() else { return Vec::new() };
        let mut at = first;
        let going = self.entries.extract_if(first.., |_| {
            at += 1;
            gone.binary_search(&(at - 1)).is_ok()
        });
        let removed: Vec<Entry> = going.collect();
        self.paths.close_up(&gone);
        self.close_up(&gone, &removed);
        removed
    }

    /// Takes virtual copies out, each named by its file and number, and
    /// gives them back as [`Self::remove`] does. The photos themselves,
    /// and their albums, stay.
    pub fn remove_copies(&mut self, copies: &[(PathBuf, u16)]) -> Vec<(Entry, Vec<String>)> {
        let gone = copies.iter().filter(|(_, copy)| *copy > 0);
        let gone = gone.filter_map(|(path, copy)| self.find_copy(path, *copy)).collect();
        let removed = self.take_out(gone);
        removed.into_iter().map(|entry| (entry, Vec::new())).collect()
    }

    /// Takes photos out of the catalog and their albums, as when they go to
    /// the trash, and gives back each with the albums it was in. Positions
    /// of the photos after them change.
    pub fn remove(&mut self, paths: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone = self.at_paths(paths.iter().map(PathBuf::as_path)).into_iter().collect();
        let removed = self.take_out(gone);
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

    /// Frees the photos away from here, as doing it for a large library
    /// takes longer than the window may wait.
    pub fn let_go(self) {
        rayon::spawn(move || drop(self));
    }

    /// Has the photos nothing is said of hold that nothing once.
    fn share_blanks(&mut self) {
        let blank = Held::<Meta>::default();
        let blanks = self.entries.iter_mut().filter(|entry| entry.meta.is_empty());
        blanks.for_each(|entry| entry.meta.clone_from(&blank));
    }

    /// Oldest first, then by path, each photo before its virtual copies,
    /// as the catalog keeps them.
    fn sort(&mut self) {
        self.entries.par_sort_by(|a, b| {
            let by_path = a.moment().cmp(&b.moment()).then_with(|| a.path().cmp(b.path()));
            by_path.then(a.copy.cmp(&b.copy))
        });
        self.paths = Paths::of(&self.entries);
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
