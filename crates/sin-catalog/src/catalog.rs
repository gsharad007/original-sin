use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sin_core::ContentHash;

use crate::albums::Albums;
use crate::duplicates;
use crate::entry::Entry;
use crate::events::{self, Event};
use crate::highlights;
use crate::meta::{Edit, Flag, Meta, Tag};
use crate::places::Gazetteer;
use crate::quality::{self, Quality};
use crate::query::Query;
use crate::stacks::Stacks;
use crate::trips::{self, Trip};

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
    /// Photos taken in this year.
    Year(i32),
    /// Photos taken in this year and month, from 1 to 12.
    Month(i32, u8),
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

/// The photos of one year, for the sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Year {
    /// The year.
    pub year: i32,
    /// How many photos were taken in it.
    pub count: usize,
    /// Each month, from 1 to 12, that has photos, with how many.
    pub months: Vec<(u8, usize)>,
}

/// The photos of one country, for the sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Country {
    /// The country's name.
    pub name: String,
    /// How many photos were taken in it.
    pub count: usize,
    /// Each town in it that has photos, with how many.
    pub towns: Vec<(String, usize)>,
}

/// Counts for every sidebar section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    /// How many photos the library holds.
    pub total: usize,
    /// How many are favourites.
    pub favorites: usize,
    /// How many are flagged as picks.
    pub picked: usize,
    /// How many are flagged as rejects.
    pub rejected: usize,
    /// How many have no date.
    pub undated: usize,
    /// How many have no keywords.
    pub untagged: usize,
    /// How many have no place.
    pub unplaced: usize,
    /// Each year that has photos, with its months.
    pub years: Vec<Year>,
    /// Each folder that has photos in it or below it, with how many.
    pub folders: Vec<(PathBuf, usize)>,
    /// Each keyword, and each it is nested in, with how many photos have it.
    pub tags: Vec<(Tag, usize)>,
    /// Each person named, with how many photos show them.
    pub people: Vec<(String, usize)>,
    /// Each camera, with how many photos it took.
    pub cameras: Vec<(String, usize)>,
    /// Each word a model named photos with, with how many.
    pub things: Vec<(String, usize)>,
    /// Runs of photos taken close together, oldest first.
    pub events: Vec<Event>,
    /// Days away from home, oldest first.
    pub trips: Vec<Trip>,
    /// Each country that has photos, with its towns.
    pub countries: Vec<Country>,
    /// Each album, with how many photos it holds.
    pub albums: Vec<(String, usize)>,
    /// Each saved search: its name and its words.
    pub searches: Vec<(String, String)>,
    /// Photos judged blurry.
    pub blurry: usize,
    /// Photos judged to have someone's eyes shut.
    pub closed_eyes: usize,
    /// Photos in bursts.
    pub in_bursts: usize,
}

/// Every photo in the library, with what is kept about it, sorted by when it
/// was taken.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    entries: Vec<Entry>,
    by_path: HashMap<PathBuf, usize>,
    stacks: Stacks,
    /// Photos a model judged near-duplicates, by content, as
    /// [`Self::liken`] found them; nothing until it has been asked.
    likened: Option<Vec<(ContentHash, ContentHash)>>,
    /// The trips found, kept until a photo's time or place changes: they
    /// take longer to find than the rest of the overview together.
    trips: OnceLock<Vec<Trip>>,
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
        self.entries.iter().position(|e| e.copy == copy && e.path() == path)
    }

    /// The photo a virtual copy was made from, or the photo itself.
    pub fn original_of(&self, at: usize) -> Option<usize> {
        self.entries.get(at).and_then(|entry| self.find(entry.path()))
    }

    /// RAW+JPEG pairs and Live Photos, by position.
    pub const fn stacks(&self) -> &Stacks {
        &self.stacks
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
        self.albums.relocate(from, &to);
        for entry in self.entries.iter_mut().filter(|entry| entry.path() == from) {
            entry.facts.path.clone_from(&to);
        }
        self.by_path.insert(to, at);
        self.stacks = Stacks::find(&self.entries);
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
        self.stacks = Stacks::find(&self.entries);
        self.forget_trips();
        Some(at)
    }

    /// Makes a virtual copy of the photo at `at`, with the same edits and
    /// details, numbered after its file's other copies and added at the
    /// end. Returns its position.
    pub fn add_copy(&mut self, at: usize) -> Option<usize> {
        let entry = self.entries.get(at)?;
        let same_file = self.entries.iter().filter(|other| other.path() == entry.path());
        let copy = same_file.map(|other| other.copy).max()?.checked_add(1)?;
        let copied = entry.copied(copy, entry.meta.clone());
        self.entries.push(copied);
        Some(self.entries.len() - 1)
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
        let (removed, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|e| gone.contains(&(e.path(), e.copy)));
        self.entries = kept;
        self.reindex();
        removed.into_iter().map(|entry| (entry, Vec::new())).collect()
    }

    /// Takes photos out of the catalog and their albums, as when they go to
    /// the trash, and gives back each with the albums it was in. Positions
    /// of the photos after them change.
    pub fn remove(&mut self, paths: &[PathBuf]) -> Vec<(Entry, Vec<String>)> {
        let gone: HashSet<&PathBuf> = paths.iter().collect();
        let (removed, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|e| gone.contains(&e.facts.path));
        self.entries = kept;
        self.reindex();
        self.forget_trips();
        removed
            .into_iter()
            .map(|entry| {
                let albums = self.albums.forget(entry.path());
                (entry, albums)
            })
            .collect()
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
        self.forget_trips();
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
        self.stacks = Stacks::find(&self.entries);
    }

    /// Applies an edit and returns the entries whose metadata really changed,
    /// each with what it held before, so the change can be undone.
    pub fn apply(&mut self, chosen: &[usize], edit: &Edit) -> Vec<(usize, Meta)> {
        let changed: Vec<(usize, Meta)> = chosen
            .iter()
            .filter_map(|&at| {
                let entry = self.entries.get_mut(at)?;
                let changed = edit.applied(&entry.meta);
                (changed != entry.meta).then(|| (at, std::mem::replace(&mut entry.meta, changed)))
            })
            .collect();
        if !changed.is_empty() && matches!(edit, Edit::Place(_) | Edit::Taken(_)) {
            self.forget_trips();
        }
        changed
    }

    /// Moves the chosen photos' times by `seconds`, as when a camera clock was
    /// wrong. Photos with no time are left alone. Returns what changed, with
    /// the metadata it replaced.
    pub fn shift_dates(&mut self, chosen: &[usize], seconds: i64) -> Vec<(usize, Meta)> {
        let shifted = |entry: &Entry| {
            let moved = entry.local()?.unix().checked_add(seconds)?;
            Some(sin_core::LocalSecond::from_unix(moved))
        };
        let edits: Vec<(usize, Edit)> = chosen
            .iter()
            .filter_map(|&at| Some((at, Edit::Taken(Some(shifted(self.entries.get(at)?)?)))))
            .collect();
        edits.iter().flat_map(|(at, edit)| self.apply(&[*at], edit)).collect()
    }

    /// Puts `meta` in place and returns what was there.
    pub fn replace_meta(&mut self, at: usize, meta: Meta) -> Option<Meta> {
        let entry = self.entries.get_mut(at)?;
        let moved = (entry.meta.place, entry.meta.taken) != (meta.place, meta.taken);
        let was = std::mem::replace(&mut entry.meta, meta);
        if moved {
            self.forget_trips();
        }
        Some(was)
    }

    /// Remembers look-alike hashes worked out after opening; returns how many
    /// entries learned one.
    pub fn learn_looks(
        &mut self,
        found: &HashMap<sin_core::ContentHash, sin_core::VisualHash>,
    ) -> usize {
        let mut learned = 0;
        for entry in &mut self.entries {
            if let Some(visual) = found.get(&entry.facts.content) {
                learned += usize::from(entry.facts.visual.replace(*visual).is_none());
            }
        }
        learned
    }

    /// Gives each entry the words for what it shows, by its content.
    pub fn see(&mut self, things: impl Fn(ContentHash) -> Vec<String>) {
        for entry in &mut self.entries {
            entry.things = things(entry.facts.content);
        }
    }

    /// Gives each entry what was judged of it, by its content.
    pub fn judge(&mut self, quality: impl Fn(ContentHash) -> Option<Quality>) {
        for entry in &mut self.entries {
            entry.quality = quality(entry.facts.content);
        }
    }

    /// Runs of photos taken one after another by one camera.
    pub fn bursts(&self) -> Vec<Vec<usize>> {
        quality::bursts(&self.entries)
    }

    /// The best photo of each burst.
    pub fn best_of_bursts(&self) -> BTreeSet<usize> {
        self.bursts().iter().filter_map(|burst| quality::best_of(burst, &self.entries)).collect()
    }

    /// Gives each entry the words written in it, by its content.
    pub fn read(&mut self, writing: impl Fn(ContentHash) -> Vec<String>) {
        for entry in &mut self.entries {
            entry.writing = writing(entry.facts.content);
        }
    }

    /// Names the town and country of each photo with a place, from
    /// `gazetteer`.
    pub fn name_places(&mut self, gazetteer: &Gazetteer) {
        let mut renamed = false;
        for entry in &mut self.entries {
            let name = entry.place().and_then(|p| gazetteer.name_of(p));
            if entry.place_name != name {
                entry.place_name = name;
                renamed = true;
            }
        }
        if renamed {
            self.forget_trips();
        }
    }

    /// The trips among the photos, oldest first.
    pub fn trips(&self) -> &[Trip] {
        self.trips.get_or_init(|| trips::find(&self.entries))
    }

    fn forget_trips(&mut self) {
        self.trips = OnceLock::new();
    }

    /// The entries in a collection that match the search, in the chosen order.
    pub fn select(&self, collection: &Collection, query: &Query, sort: Sort) -> Vec<usize> {
        let saved = match collection {
            Collection::Search(name) => self.albums.search(name).map(Query::parse),
            _ => None,
        };
        let groups = self.groups(collection);
        let members: Option<BTreeSet<usize>> =
            groups.as_ref().map(|groups| groups.iter().flatten().copied().collect());
        let mut chosen: Vec<usize> = (self.entries.iter().enumerate())
            .filter(|&(at, entry)| self.belongs((at, entry), collection, members.as_ref()))
            .filter(|(_, entry)| saved.as_ref().is_none_or(|q| q.matches(entry, &self.albums)))
            .filter(|(_, entry)| query.matches(entry, &self.albums))
            .map(|(at, _)| at)
            .collect();
        self.order(&mut chosen, sort);
        if let Some(groups) = groups {
            keep_groups_together(&mut chosen, &groups);
        }
        chosen
    }

    /// The groups a collection is made of, if it is made of groups.
    fn groups(&self, collection: &Collection) -> Option<Vec<Vec<usize>>> {
        match collection {
            Collection::Duplicates => Some(self.duplicate_groups()),
            Collection::Bursts => Some(self.bursts()),
            _ => None,
        }
    }

    fn belongs(
        &self,
        (at, entry): (usize, &Entry),
        collection: &Collection,
        members: Option<&BTreeSet<usize>>,
    ) -> bool {
        match collection {
            Collection::All | Collection::Search(_) => true,
            Collection::Folder(folder) => entry.folder().starts_with(folder),
            Collection::Album(name) => self.albums.contains(name, entry.path()),
            Collection::Paths(paths) => paths.iter().any(|p| p == entry.path()),
            Collection::Duplicates | Collection::Bursts => {
                members.is_some_and(|members| members.contains(&at))
            }
            Collection::Blurry => entry.quality.is_some_and(Quality::is_blurry),
            Collection::ClosedEyes => entry.quality.is_some_and(Quality::has_closed_eyes),
            other => Self::belongs_by_date(entry, other)
                .unwrap_or_else(|| Self::belongs_by_meta(entry, other)),
        }
    }

    fn belongs_by_date(entry: &Entry, collection: &Collection) -> Option<bool> {
        let date = entry.date();
        Some(match collection {
            Collection::Year(year) => date.is_some_and(|d| d.year() == *year),
            Collection::Month(year, month) => {
                date.is_some_and(|d| d.year() == *year && u8::from(d.month()) == *month)
            }
            Collection::Undated => date.is_none(),
            Collection::OnThisDay(month, day) => {
                date.is_some_and(|d| u8::from(d.month()) == *month && d.day() == *day)
            }
            Collection::Event(first, last) => {
                entry.taken().is_some_and(|at| (*first..=*last).contains(&at))
            }
            other => return Self::belongs_by_judgement(entry, other),
        })
    }

    /// Whether the photo is a favourite, picked or rejected as the
    /// collection asks; none for other collections.
    fn belongs_by_judgement(entry: &Entry, collection: &Collection) -> Option<bool> {
        Some(match collection {
            Collection::Favorites => entry.meta.favorite,
            Collection::Picked => entry.meta.flag == Flag::Picked,
            Collection::Rejected => entry.meta.flag == Flag::Rejected,
            _ => return None,
        })
    }

    fn belongs_by_meta(entry: &Entry, collection: &Collection) -> bool {
        match collection {
            Collection::Tag(tag) => entry.meta.tags.iter().any(|t| t.is_within(tag)),
            Collection::Untagged => entry.meta.tags.is_empty(),
            Collection::Person(name) => entry.meta.has_person(name),
            Collection::Thing(word) => entry.things.contains(word),
            Collection::Camera(camera) => entry.camera() == Some(camera.as_str()),
            other => Self::belongs_by_place(entry, other),
        }
    }

    /// Whether the photo was taken in the country, town or area the
    /// collection names, or has no place when it asks for that.
    fn belongs_by_place(entry: &Entry, collection: &Collection) -> bool {
        let place = entry.place();
        let named = entry.place_name.as_ref();
        match collection {
            Collection::Country(country) => named.is_some_and(|n| &n.country == country),
            Collection::Town(town, country) => {
                named.is_some_and(|n| &n.city == town && &n.country == country)
            }
            Collection::Unplaced => place.is_none(),
            Collection::Area(bounds) => {
                place.is_some_and(|p| bounds.contains(p.latitude(), p.longitude()))
            }
            _ => false,
        }
    }

    fn order(&self, chosen: &mut [usize], sort: Sort) {
        let entry = |at: usize| self.entries.get(at);
        match sort.key {
            SortKey::Date => chosen.sort_by_key(|&at| (entry(at).map(Entry::moment), at)),
            SortKey::Name => {
                chosen.sort_by_cached_key(|&at| (entry(at).map(|e| e.name().to_lowercase()), at));
            }
            SortKey::Rating => {
                chosen.sort_by_key(|&at| (entry(at).map(|e| (e.meta.rating, e.moment())), at));
            }
            SortKey::Size => chosen.sort_by_key(|&at| (entry(at).map(|e| e.facts.bytes), at)),
            SortKey::Folder => chosen.sort_by_key(|&at| entry(at).map(Entry::path)),
        }
        if sort.descending {
            chosen.reverse();
        }
    }

    /// Groups of identical files, then groups of look-alikes; a virtual
    /// copy is no duplicate of its photo.
    pub fn duplicate_groups(&self) -> Vec<Vec<usize>> {
        let photos = || self.entries.iter().enumerate().filter(|(_, e)| !e.is_copy());
        let hashes: Vec<_> = photos().map(|(at, e)| (at, e.facts.content)).collect();
        let looks: Vec<_> = photos().filter_map(|(at, e)| Some((at, e.facts.visual?))).collect();
        let mut groups = duplicates::identical(&hashes);
        groups.extend(duplicates::alike(&looks));
        groups.extend(self.likened_groups());
        groups
    }

    /// Notes which photos, each taken soon after another, a model finds
    /// near-duplicates of each other, such as a scene shot again; they are
    /// then among the copies and look-alikes. `point` gives what the model
    /// made of a photo, if it has looked at it, and `alike` compares two.
    /// Videos, virtual copies and files stacked together are not compared.
    pub fn liken<P>(
        &mut self,
        point: impl Fn(ContentHash) -> Option<P>,
        alike: impl Fn(&P, &P) -> bool,
    ) {
        let photos = self.entries.iter().enumerate().filter(|(_, e)| !e.is_copy() && !e.is_video());
        let mut seen: Vec<(usize, P)> = Vec::new();
        let mut times: Vec<(i64, usize)> = Vec::new();
        for (at, entry) in photos {
            let Some((taken, made)) = entry.taken().zip(point(entry.facts.content)) else {
                continue;
            };
            times.push((taken, seen.len()));
            seen.push((at, made));
        }
        let cover = |at: usize| self.stacks.cover_of(at).unwrap_or(at);
        let likened = duplicates::nearby(times).into_iter().filter_map(|(one, other)| {
            let ((a, one), (b, other)) = (seen.get(one)?, seen.get(other)?);
            let content = |at: usize| self.entries.get(at).map(|entry| entry.facts.content);
            let (first, second) = (content(*a)?, content(*b)?);
            let worth = cover(*a) != cover(*b) && first != second;
            (worth && alike(one, other)).then_some((first, second))
        });
        self.likened = Some(likened.collect());
    }

    /// Whether [`Self::liken`] has been asked since the catalog was made
    /// or [`Self::forget_likeness`] last called.
    pub const fn is_likened(&self) -> bool {
        self.likened.is_some()
    }

    /// Drops what [`Self::liken`] found, as when the model has looked at
    /// more photos.
    pub fn forget_likeness(&mut self) {
        self.likened = None;
    }

    /// The groups [`Self::liken`] found, by position.
    fn likened_groups(&self) -> Vec<Vec<usize>> {
        let Some(likened) = self.likened.as_ref().filter(|pairs| !pairs.is_empty()) else {
            return Vec::new();
        };
        let mut first: HashMap<ContentHash, usize> = HashMap::new();
        for (at, entry) in self.entries.iter().enumerate().filter(|(_, e)| !e.is_copy()) {
            first.entry(entry.facts.content).or_insert(at);
        }
        let pairs = likened.iter().filter_map(|(a, b)| Some((*first.get(a)?, *first.get(b)?)));
        duplicates::paired(self.entries.len(), pairs)
    }

    /// The best and most varied of `chosen`, in its order, one of each
    /// burst or set of look-alikes: see [`highlights::pick`].
    pub fn highlights(&self, chosen: &[usize]) -> Vec<usize> {
        highlights::pick(&self.entries, chosen, &self.alike_among(chosen))
    }

    /// Sets of photos among `chosen` of which one will do: copies of one
    /// file, and photos taken within a quarter of an hour of each other
    /// that look alike, that the description model found near-duplicates,
    /// or that one camera took in a burst. Comparing only photos taken
    /// near each other keeps this quick for a whole library.
    fn alike_among(&self, chosen: &[usize]) -> Vec<Vec<usize>> {
        let photos: Vec<(usize, &Entry)> = (chosen.iter())
            .filter_map(|&at| Some((at, self.entries.get(at)?)))
            .filter(|(_, entry)| !entry.is_copy())
            .collect();
        let mut pairs = self.taken_alike(&photos);
        let contents: Vec<(usize, ContentHash)> = photos
            .iter()
            .enumerate()
            .map(|(local, (_, entry))| (local, entry.facts.content))
            .collect();
        let copies = duplicates::identical(&contents);
        pairs.extend(
            copies.iter().flat_map(|set| set.iter().copied().zip(set.iter().copied().skip(1))),
        );
        let sets = duplicates::paired(photos.len(), pairs);
        let chosen = |local: usize| photos.get(local).map(|&(at, _)| at);
        sets.into_iter().map(|set| set.into_iter().filter_map(chosen).collect()).collect()
    }

    /// Pairs of `photos`, by their place in it, taken within a quarter of
    /// an hour of each other that look alike, were found near-duplicates,
    /// or were taken by one camera in a burst.
    fn taken_alike(&self, photos: &[(usize, &Entry)]) -> Vec<(usize, usize)> {
        let times =
            photos.iter().enumerate().filter_map(|(local, (_, e))| Some((e.taken()?, local)));
        let likened: HashSet<(ContentHash, ContentHash)> =
            self.likened.iter().flatten().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
        let same = |&(a, b): &(usize, usize)| {
            let (Some(&(_, one)), Some(&(_, other))) = (photos.get(a), photos.get(b)) else {
                return false;
            };
            let looks =
                one.facts.visual.zip(other.facts.visual).is_some_and(|(x, y)| x.looks_like(y));
            let burst = one.camera().is_some()
                && one.camera() == other.camera()
                && one
                    .taken()
                    .zip(other.taken())
                    .is_some_and(|(x, y)| (x - y).abs() <= quality::BURST_GAP);
            looks || burst || likened.contains(&(one.facts.content, other.facts.content))
        };
        duplicates::nearby(times.collect()).into_iter().filter(same).collect()
    }

    /// Every photo that has a near-duplicate.
    pub fn duplicates(&self) -> BTreeSet<usize> {
        self.duplicate_groups().into_iter().flatten().collect()
    }

    /// The counts the sidebar shows.
    pub fn overview(&self) -> Overview {
        let mut counts = Counts::default();
        self.entries.iter().for_each(|entry| counts.take(entry));
        let mut overview = counts.finish(&self.albums);
        overview.events = events::find(&self.entries);
        overview.trips = self.trips().to_vec();
        overview.in_bursts = self.bursts().iter().map(Vec::len).sum();
        overview
    }
}

/// Puts the members of each group next to each other, the groups in
/// their own order, each keeping the order chosen within it.
fn keep_groups_together(chosen: &mut [usize], groups: &[Vec<usize>]) {
    let group_of: HashMap<usize, usize> = groups
        .iter()
        .enumerate()
        .flat_map(|(group, members)| members.iter().map(move |&m| (m, group)))
        .collect();
    chosen.sort_by_key(|at| group_of.get(at).copied());
}

#[derive(Default)]
struct Counts {
    overview: Overview,
    months: BTreeMap<(i32, u8), usize>,
    folders: BTreeMap<PathBuf, usize>,
    tags: BTreeMap<Tag, usize>,
    people: BTreeMap<String, usize>,
    cameras: BTreeMap<String, usize>,
    things: BTreeMap<String, usize>,
    towns: BTreeMap<(String, String), usize>,
}

impl Counts {
    fn take(&mut self, entry: &Entry) {
        let tally = |found: bool| usize::from(found);
        let o = &mut self.overview;
        o.total += 1;
        o.favorites += tally(entry.meta.favorite);
        o.picked += tally(entry.meta.flag == Flag::Picked);
        o.rejected += tally(entry.meta.flag == Flag::Rejected);
        o.untagged += tally(entry.meta.tags.is_empty());
        o.unplaced += tally(entry.place().is_none());
        o.blurry += tally(entry.quality.is_some_and(Quality::is_blurry));
        o.closed_eyes += tally(entry.quality.is_some_and(Quality::has_closed_eyes));
        match entry.date() {
            Some(date) => {
                *self.months.entry((date.year(), u8::from(date.month()))).or_default() += 1;
            }
            None => o.undated += 1,
        }
        self.take_groups(entry);
    }

    fn take_groups(&mut self, entry: &Entry) {
        for folder in entry.folder().ancestors().filter(|f| !f.as_os_str().is_empty()) {
            *self.folders.entry(folder.to_path_buf()).or_default() += 1;
        }
        let tags: BTreeSet<Tag> = entry
            .meta
            .tags
            .iter()
            .flat_map(|t| std::iter::successors(Some(t.clone()), Tag::parent))
            .collect();
        for tag in tags {
            *self.tags.entry(tag).or_default() += 1;
        }
        self.take_labels(entry);
    }

    fn take_labels(&mut self, entry: &Entry) {
        for name in entry.meta.names() {
            *self.people.entry(name.to_owned()).or_default() += 1;
        }
        if let Some(camera) = entry.camera() {
            *self.cameras.entry(camera.to_owned()).or_default() += 1;
        }
        for thing in &entry.things {
            *self.things.entry(thing.clone()).or_default() += 1;
        }
        if let Some(name) = &entry.place_name {
            *self.towns.entry((name.country.clone(), name.city.clone())).or_default() += 1;
        }
    }

    fn finish(self, albums: &Albums) -> Overview {
        let mut overview = self.overview;
        overview.years = years(&self.months);
        overview.folders = self.folders.into_iter().collect();
        overview.tags = self.tags.into_iter().collect();
        overview.people = self.people.into_iter().collect();
        overview.cameras = self.cameras.into_iter().collect();
        overview.things = self.things.into_iter().collect();
        overview.things.sort_by_cached_key(|(thing, _)| thing.to_lowercase());
        overview.countries = countries(self.towns);
        overview.albums = albums.names().map(|n| (n.to_owned(), albums.count(n))).collect();
        overview.searches = albums.searches().map(|(n, q)| (n.to_owned(), q.to_owned())).collect();
        overview
    }
}

fn years(months: &BTreeMap<(i32, u8), usize>) -> Vec<Year> {
    let mut years: BTreeMap<i32, Year> = BTreeMap::new();
    for (&(year, month), &count) in months {
        let found = years.entry(year).or_insert_with(|| Year { year, ..Year::default() });
        found.count += count;
        found.months.push((month, count));
    }
    years.into_values().rev().collect()
}

fn countries(towns: BTreeMap<(String, String), usize>) -> Vec<Country> {
    let mut countries: BTreeMap<String, Country> = BTreeMap::new();
    for ((country, town), count) in towns {
        let found = countries
            .entry(country.clone())
            .or_insert_with(|| Country { name: country, ..Country::default() });
        found.count += count;
        found.towns.push((town, count));
    }
    countries.into_values().collect()
}

#[cfg(test)]
mod tests {
    use sin_core::{Camera, ContentHash, Facts, LocalSecond, MediaKind, Place, VisualHash};

    use super::*;
    use crate::entry::PlaceName;
    use crate::meta::{Face, Rating};

    fn entry(path: &str, when: Option<&str>, meta: Meta) -> Entry {
        let size = u8::try_from(path.len()).unwrap_or(0);
        let content = ContentHash::from_bytes([size; 32]);
        let facts = Facts {
            local: when.and_then(LocalSecond::parse_exif),
            bytes: u64::from(size),
            ..Facts::bare(PathBuf::from(path), MediaKind::Photo, content)
        };
        Entry::new(facts, meta)
    }

    fn paris() -> Entry {
        let meta = Meta {
            favorite: true,
            rating: Rating::new(5).expect("rating"),
            tags: Tag::parse("Places/France").into_iter().collect(),
            people: vec![Face { name: "Ada".into(), area: None }],
            place: Place::try_new(48.85, 2.35, None),
            ..Meta::default()
        };
        let mut paris = entry("2023/paris.jpg", Some("2023:05:14 10:00:00"), meta);
        paris.place_name = Some(PlaceName { city: "Paris".into(), country: "France".into() });
        paris.facts.camera = Camera::parse("Pixel");
        paris
    }

    fn catalog() -> Catalog {
        let flagged = |flag| Meta { flag, ..Meta::default() };
        let rome = entry("2023/sub/rome.jpg", Some("2023:06:01 10:00:00"), flagged(Flag::Picked));
        let old = entry("2019/old.jpg", Some("2019:05:14 08:00:00"), flagged(Flag::Rejected));
        let undated = entry("misc/none.png", None, Meta::default());
        let mut albums = Albums::default();
        albums.add("Trip", [Path::new("2023/paris.jpg")]);
        albums.save_search("Five", "rating>=5");
        Catalog::new(vec![rome, undated, paris(), old], albums)
    }

    fn names(catalog: &Catalog, chosen: &[usize]) -> Vec<String> {
        chosen.iter().map(|&at| catalog.entries()[at].name()).collect()
    }

    fn pick(collection: &Collection) -> Vec<String> {
        let catalog = catalog();
        names(&catalog, &catalog.select(collection, &Query::default(), Sort::default()))
    }

    /// Twelve days of photos at home in London, then five unplaced ones.
    fn home_then_away() -> Catalog {
        let london = Meta { place: Place::try_new(51.5, -0.12, None), ..Meta::default() };
        let mut photos: Vec<Entry> = (1..=12)
            .map(|day| {
                let when = format!("2023:03:{day:02} 12:00:00");
                entry(&format!("home/{day:02}.jpg"), Some(&when), london.clone())
            })
            .collect();
        photos.extend((1..=5).map(|n| {
            entry(
                &format!("away/{n}.jpg"),
                Some(&format!("2023:04:20 1{n}:00:00")),
                Meta::default(),
            )
        }));
        Catalog::new(photos, Albums::default())
    }

    #[test]
    fn trips_are_found_again_only_once_a_time_or_place_changes() {
        let mut catalog = home_then_away();
        assert_eq!(catalog.overview().trips, []);
        let away: Vec<usize> = (12..17).collect();
        let lisbon = Place::try_new(38.72, -9.14, None);
        let before = catalog.apply(&away, &Edit::Place(lisbon));
        assert_eq!(catalog.trips().len(), 1);
        drop(catalog.apply(&away, &Edit::Rate(Rating::new(3).expect("rating"))));
        assert_eq!(catalog.overview().trips.len(), 1);
        for (at, meta) in before {
            drop(catalog.replace_meta(at, meta));
        }
        assert_eq!(catalog.trips(), []);
        drop(catalog.apply(&away, &Edit::Place(lisbon)));
        let gone = catalog.remove(&[PathBuf::from("away/1.jpg"), PathBuf::from("away/2.jpg")]);
        assert_eq!(catalog.trips(), [], "three photos are too few");
        catalog.restore(gone);
        assert_eq!(catalog.trips().len(), 1);
    }

    /// Two shots of a burst, two look-alikes ten minutes apart, two
    /// look-alikes months apart, and two copies of one file.
    const ALIKE: [(&str, &str); 8] = [
        ("a1.jpg", "2024:01:01 10:00:00"),
        ("a2.jpg", "2024:01:01 10:00:01"),
        ("b1.jpg", "2024:01:01 11:00:00"),
        ("b22.jpg", "2024:01:01 11:10:00"),
        ("c1.jpg", "2024:01:01 12:00:00"),
        ("c22.jpg", "2024:03:01 12:00:00"),
        ("d1.jpg", "2024:01:02 09:00:00"),
        ("d22.jpg", "2024:05:02 09:00:00"),
    ];

    fn alike_photos() -> Catalog {
        let shot = |(n, (path, when)): (u8, (&str, &str))| {
            let mut photo = entry(path, Some(when), Meta::default());
            photo.facts.content = ContentHash::from_bytes([100 + n; 32]);
            photo
        };
        let mut photos: Vec<Entry> = (0u8..).zip(ALIKE).map(shot).collect();
        for photo in &mut photos[..2] {
            photo.facts.camera = Camera::parse("Pixel");
        }
        photos[2].facts.visual = Some(VisualHash::from_bits(0b1111));
        photos[3].facts.visual = Some(VisualHash::from_bits(0b1110));
        photos[4].facts.visual = Some(VisualHash::from_bits(u64::MAX));
        photos[5].facts.visual = Some(VisualHash::from_bits(u64::MAX));
        photos[7].facts.content = photos[6].facts.content;
        Catalog::new(photos, Albums::default())
    }

    #[test]
    fn highlights_take_one_of_each_copy_burst_and_look_alike_taken_near_in_time() {
        let catalog = alike_photos();
        let all: Vec<usize> = (0..catalog.len()).collect();
        let mut sets: Vec<Vec<String>> =
            catalog.alike_among(&all).iter().map(|set| names(&catalog, set)).collect();
        sets.sort();
        assert_eq!(sets, [["a1.jpg", "a2.jpg"], ["b1.jpg", "b22.jpg"], ["d1.jpg", "d22.jpg"]]);
        assert_eq!(catalog.highlights(&all).len(), 5);
    }

    #[test]
    fn trips_take_the_names_of_their_places_once_named() {
        let mut catalog = home_then_away();
        let away: Vec<usize> = (12..17).collect();
        drop(catalog.apply(&away, &Edit::Place(Place::try_new(38.72, -9.14, None))));
        assert_eq!(catalog.trips()[0].name, None);
        let gazetteer = Gazetteer::from_text("London\tUK\t51.5\t-0.12\nLisbon\tPT\t38.72\t-9.14\n");
        catalog.name_places(&gazetteer);
        assert_eq!(catalog.trips()[0].name.as_deref(), Some("Lisbon"));
        catalog.name_places(&gazetteer);
        assert_eq!(catalog.overview().trips[0].name.as_deref(), Some("Lisbon"));
    }

    #[test]
    fn moved_photos_keep_their_place_and_albums() {
        let mut catalog = catalog();
        let at = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
        let moved = catalog.relocate(Path::new("2023/paris.jpg"), "trips/paris.jpg".into());
        assert_eq!(moved, Some(at));
        assert_eq!(catalog.find(Path::new("trips/paris.jpg")), Some(at));
        assert_eq!(catalog.find(Path::new("2023/paris.jpg")), None);
        assert!(catalog.albums.contains("Trip", Path::new("trips/paris.jpg")));
        assert_eq!(catalog.relocate(Path::new("gone.jpg"), "x.jpg".into()), None);
        let taken = catalog.relocate(Path::new("2019/old.jpg"), "trips/paris.jpg".into());
        assert_eq!(taken, None, "a path already in the catalog");
        assert!(catalog.find(Path::new("2019/old.jpg")).is_some());
    }

    fn paths_of(catalog: &Catalog, path: &str) -> Vec<u16> {
        let same = catalog.entries().iter().filter(|e| e.path() == Path::new(path));
        same.map(|e| e.copy).collect()
    }

    #[test]
    fn virtual_copies_are_numbered_and_found_through_their_photo() {
        let mut catalog = catalog();
        let paris = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
        let first = catalog.add_copy(paris).expect("copy");
        catalog.entries[first].meta.favorite = false;
        let second = catalog.add_copy(first).expect("copy of the copy");
        assert_eq!(names(&catalog, &[first, second]), ["paris.jpg (copy 1)", "paris.jpg (copy 2)"]);
        assert!(!catalog.entries()[second].meta.favorite, "a copy of a copy keeps its edits");
        let path = Path::new("2023/paris.jpg");
        let found = [catalog.find(path), catalog.find_copy(path, 2), catalog.find_copy(path, 3)];
        assert_eq!(found, [Some(paris), Some(second), None]);
        let originals = [catalog.original_of(second), catalog.original_of(paris)];
        assert_eq!(originals, [Some(paris); 2]);
        assert_eq!(catalog.duplicates(), BTreeSet::new(), "a copy is no duplicate");
        assert_eq!(catalog.add_copy(99), None);
        let shown = catalog.select(&Collection::Favorites, &Query::default(), Sort::default());
        assert_eq!(names(&catalog, &shown), ["paris.jpg"]);
    }

    #[test]
    fn virtual_copies_move_with_their_photo_and_go_alone() {
        let mut catalog = catalog();
        let paris = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
        let first = catalog.add_copy(paris).expect("copy");
        catalog.add_copy(first).expect("second copy");
        catalog.relocate(Path::new("2023/paris.jpg"), "trips/paris.jpg".into());
        assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 1, 2]);
        let removed =
            catalog.remove_copies(&[("trips/paris.jpg".into(), 1), ("trips/paris.jpg".into(), 0)]);
        assert_eq!(
            removed.iter().map(|(e, albums)| (e.copy, albums.len())).collect::<Vec<_>>(),
            [(1, 0)]
        );
        assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 2]);
        assert!(catalog.albums.contains("Trip", Path::new("trips/paris.jpg")));
        catalog.restore(removed);
        assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 1, 2], "each after its photo");
        let binned = catalog.remove(&["trips/paris.jpg".into()]);
        assert_eq!((binned.len(), catalog.len()), (3, 3));
    }

    #[test]
    fn binned_photos_leave_and_can_come_back() {
        let mut catalog = catalog();
        let removed = catalog.remove(&["2023/paris.jpg".into(), "misc/none.png".into()]);
        assert_eq!(removed.len(), 2);
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog.albums.count("Trip"), 0);
        let rome = catalog.find(Path::new("2023/sub/rome.jpg")).expect("rome");
        assert_eq!(catalog.entries()[rome].name(), "rome.jpg");
        catalog.restore(removed);
        assert_eq!(catalog.len(), 4);
        assert!(catalog.albums.contains("Trip", Path::new("2023/paris.jpg")));
        let back = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
        assert!(catalog.entries()[back].meta.favorite);
    }

    #[test]
    fn the_timeline_is_ordered_by_capture_time() {
        let catalog = catalog();
        assert_eq!(
            names(&catalog, &[0, 1, 2, 3]),
            ["none.png", "old.jpg", "paris.jpg", "rome.jpg"]
        );
        assert_eq!(pick(&Collection::All), ["rome.jpg", "paris.jpg", "old.jpg", "none.png"]);
        assert_eq!(catalog.find(Path::new("2019/old.jpg")), Some(1));
        assert_eq!(catalog.len(), 4);
    }

    #[expect(clippy::too_many_lines, reason = "one row per collection reads best as a table")]
    fn cases() -> Vec<(Collection, &'static str)> {
        let tag = Tag::parse("Places").expect("tag");
        let area = Bounds { south: 40.0, west: 0.0, north: 50.0, east: 5.0 };
        vec![
            (Collection::Favorites, "paris"),
            (Collection::Picked, "rome"),
            (Collection::Rejected, "old"),
            (Collection::Year(2023), "rome paris"),
            (Collection::Month(2023, 5), "paris"),
            (Collection::Undated, "none"),
            (Collection::Folder("2023".into()), "rome paris"),
            (Collection::Album("Trip".into()), "paris"),
            (Collection::Search("Five".into()), "paris"),
            (Collection::Tag(tag), "paris"),
            (Collection::Untagged, "rome old none"),
            (Collection::Person("ada".into()), "paris"),
            (Collection::Camera("pixel".into()), "paris"),
            (Collection::Country("France".into()), "paris"),
            (Collection::Town("Paris".into(), "France".into()), "paris"),
            (Collection::Unplaced, "rome old none"),
            (Collection::Area(area), "paris"),
            (Collection::OnThisDay(5, 14), "paris old"),
            (Collection::Paths(vec!["2019/old.jpg".into()]), "old"),
        ]
    }

    #[test]
    fn every_collection_picks_its_own_photos() {
        for (collection, wanted) in cases() {
            let stems: Vec<String> = pick(&collection)
                .iter()
                .map(|n| n.split('.').next().unwrap_or_default().to_owned())
                .collect();
            assert_eq!(stems.join(" "), wanted, "{collection:?}");
        }
    }

    #[test]
    fn bounds_can_cross_the_date_line() {
        let pacific = Bounds { south: -10.0, west: 170.0, north: 10.0, east: -170.0 };
        assert!(pacific.contains(0.0, 179.0) && pacific.contains(0.0, -175.0));
        assert!(!pacific.contains(0.0, 0.0) && !pacific.contains(20.0, 179.0));
    }

    #[test]
    fn sorting_follows_the_chosen_key() {
        let catalog = catalog();
        let by = |key, descending| {
            names(
                &catalog,
                &catalog.select(&Collection::All, &Query::default(), Sort { key, descending }),
            )
        };
        assert_eq!(by(SortKey::Name, false), ["none.png", "old.jpg", "paris.jpg", "rome.jpg"]);
        assert_eq!(by(SortKey::Rating, true)[0], "paris.jpg");
        assert_eq!(by(SortKey::Size, false)[0], "old.jpg");
        assert_eq!(by(SortKey::Folder, false), ["old.jpg", "paris.jpg", "rome.jpg", "none.png"]);
        let searched = catalog.select(&Collection::All, &Query::parse("is:pick"), Sort::default());
        assert_eq!(names(&catalog, &searched), ["rome.jpg"]);
    }

    #[test]
    fn shifting_dates_moves_each_photo_from_its_own_time() {
        let mut catalog = catalog();
        let dated: Vec<usize> = (0..catalog.entries().len())
            .filter(|&at| catalog.entries()[at].local().is_some())
            .collect();
        let before: Vec<i64> =
            dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
        let all: Vec<usize> = (0..catalog.entries().len()).collect();
        let changed = catalog.shift_dates(&all, 3_600);
        assert_eq!(changed.len(), dated.len());
        let after: Vec<i64> =
            dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
        assert!(before.iter().zip(&after).all(|(b, a)| a - b == 3_600));
        drop(catalog.apply(&all, &Edit::Taken(None)));
        let back: Vec<i64> =
            dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
        assert_eq!(back, before);
    }

    #[test]
    fn edits_report_only_real_changes() {
        let mut catalog = catalog();
        let changed = catalog.apply(&[0, 2, 99], &Edit::Favorite(true));
        assert_eq!(changed.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0]);
        assert!(!changed[0].1.favorite);
        let before = catalog.replace_meta(0, Meta::default());
        assert!(before.is_some_and(|m| m.favorite) && !catalog.entries()[0].meta.favorite);
        assert!(catalog.replace_meta(99, Meta::default()).is_none());
    }

    #[test]
    fn duplicates_group_identical_and_alike_photos() {
        let twin = |(path, bits): (&str, Option<u64>)| {
            let mut e = entry(path, None, Meta::default());
            e.facts.visual = bits.map(VisualHash::from_bits);
            e
        };
        let twins = [
            ("a/1.jpg", Some(0)),
            ("b/1.jpg", None),
            ("c/22.jpg", Some(1)),
            ("d/333.jpg", Some(u64::MAX)),
        ];
        let catalog = Catalog::new(twins.map(twin).into(), Albums::default());
        assert_eq!(catalog.duplicate_groups().len(), 2);
        let found = names(
            &catalog,
            &catalog.select(&Collection::Duplicates, &Query::default(), Sort::default()),
        );
        assert_eq!(found.len(), 3);
        assert!(!found.contains(&"333.jpg".to_owned()));
    }

    /// Two photos five minutes apart, one two hours later, a video, a raw
    /// file and its JPEG, and a virtual copy.
    fn shot_again() -> Catalog {
        let at = |path: &str, when: &str| entry(path, Some(when), Meta::default());
        let mut video = at("videos/clip.mp4", "2024:05:01 10:01:00");
        video.facts.kind = MediaKind::Video;
        let entries = vec![
            at("a.jpg", "2024:05:01 10:00:00"),
            at("bb.jpg", "2024:05:01 10:05:00"),
            at("much-later.jpg", "2024:05:01 12:00:00"),
            video,
            at("s/IMG.CR2", "2024:05:01 13:00:00"),
            at("s/IMG.JPEG", "2024:05:01 13:00:00"),
        ];
        let mut catalog = Catalog::new(entries, Albums::default());
        catalog.add_copy(0).expect("a copy");
        catalog
    }

    #[test]
    fn photos_a_model_finds_alike_join_the_look_alikes_when_taken_soon_after() {
        let mut catalog = shot_again();
        let duplicates = |catalog: &Catalog| {
            let all = catalog.select(&Collection::Duplicates, &Query::default(), Sort::default());
            names(catalog, &all)
        };
        assert!(!catalog.is_likened());
        catalog.liken(|_| Some(()), |(), ()| false);
        assert_eq!(duplicates(&catalog), Vec::<String>::new());
        catalog.liken(|_| None::<()>, |(), ()| true);
        assert_eq!(duplicates(&catalog), Vec::<String>::new(), "nothing looked at");
        catalog.liken(|_| Some(()), |(), ()| true);
        assert_eq!(duplicates(&catalog), ["bb.jpg", "a.jpg"], "newest first");
        catalog.forget_likeness();
        assert!(!catalog.is_likened() && duplicates(&catalog).is_empty());
    }

    #[test]
    fn blurry_photos_shut_eyes_and_bursts_are_collections() {
        let mut catalog = catalog();
        let judged = |sharpness, eyes_closed| Some(Quality { sharpness, faces: 1, eyes_closed });
        let soft = ContentHash::from_bytes([u8::try_from("2019/old.jpg".len()).unwrap_or(0); 32]);
        catalog.judge(|content| if content == soft { judged(3, 1) } else { judged(80, 0) });
        assert_eq!(pick_from(&catalog, &Collection::Blurry), ["old.jpg"]);
        assert_eq!(pick_from(&catalog, &Collection::ClosedEyes), ["old.jpg"]);
        let overview = catalog.overview();
        assert_eq!((overview.blurry, overview.closed_eyes, overview.in_bursts), (1, 1, 0));
        assert_eq!(pick_from(&catalog, &Collection::Bursts), Vec::<String>::new());
    }

    #[test]
    fn bursts_are_kept_together_with_their_best() {
        let shot = |path: &str, second: &str| {
            let mut entry =
                entry(path, Some(&format!("2024:05:01 10:00:{second}")), Meta::default());
            entry.facts.camera = Camera::parse("pixel");
            entry
        };
        let mut sharp = shot("b2.jpg", "01");
        sharp.quality = Some(Quality { sharpness: 90, faces: 0, eyes_closed: 0 });
        let shots = vec![shot("a1.jpg", "00"), sharp, shot("c3.jpg", "40"), shot("d44.jpg", "41")];
        let catalog = Catalog::new(shots, Albums::default());
        let sort = Sort { key: SortKey::Name, descending: true };
        let chosen = catalog.select(&Collection::Bursts, &Query::default(), sort);
        assert_eq!(names(&catalog, &chosen), ["b2.jpg", "a1.jpg", "d44.jpg", "c3.jpg"]);
        assert_eq!(catalog.overview().in_bursts, 4);
        let best = catalog.best_of_bursts();
        let best: Vec<_> = best.iter().map(|&at| catalog.entries()[at].name()).collect();
        assert_eq!(best, ["b2.jpg", "c3.jpg"]);
    }

    fn pick_from(catalog: &Catalog, collection: &Collection) -> Vec<String> {
        names(catalog, &catalog.select(collection, &Query::default(), Sort::default()))
    }

    #[test]
    fn the_overview_counts_every_section() {
        let overview = catalog().overview();
        assert_eq!(
            (overview.total, overview.favorites, overview.picked, overview.rejected),
            (4, 1, 1, 1)
        );
        assert_eq!((overview.undated, overview.untagged, overview.unplaced), (1, 3, 3));
        assert_eq!(overview.years[0], Year { year: 2023, count: 2, months: vec![(5, 1), (6, 1)] });
        assert_eq!(overview.years[1].year, 2019);
    }

    #[test]
    fn the_overview_groups_folders_tags_and_labels() {
        let overview = catalog().overview();
        assert!(overview.folders.contains(&(PathBuf::from("2023"), 2)));
        assert!(overview.folders.contains(&(PathBuf::from("2023/sub"), 1)));
        let tags: Vec<_> = overview.tags.iter().map(|(t, c)| (t.as_str(), *c)).collect();
        assert_eq!(tags, [("Places", 1), ("Places/France", 1)]);
        assert_eq!(overview.people, [("Ada".to_owned(), 1)]);
        assert_eq!(overview.cameras, [("pixel".to_owned(), 1)]);
        assert_eq!(overview.countries[0].towns, [("Paris".to_owned(), 1)]);
        assert_eq!(overview.albums, [("Trip".to_owned(), 1)]);
        assert_eq!(overview.searches[0].0, "Five");
    }

    #[test]
    fn things_seen_make_a_collection_and_a_count() {
        let mut catalog = catalog();
        let rome = catalog.find(Path::new("2023/sub/rome.jpg")).expect("rome");
        let rome_content = catalog.entries()[rome].facts.content;
        catalog.see(|content| {
            if content == rome_content { vec!["church".into(), "Bell cote".into()] } else { vec![] }
        });
        assert_eq!(pick_in(&catalog, &Collection::Thing("church".into())), ["rome.jpg"]);
        let overview = catalog.overview();
        assert_eq!(overview.things, [("Bell cote".to_owned(), 1), ("church".to_owned(), 1)]);
        let found = catalog.select(&Collection::All, &Query::parse("church"), Sort::default());
        assert_eq!(names(&catalog, &found), ["rome.jpg"]);
    }

    #[test]
    fn a_run_of_photos_makes_an_event_to_browse() {
        let times = ["10:00", "10:05", "11:00", "12:30", "13:00"];
        let mut entries: Vec<Entry> = times
            .iter()
            .enumerate()
            .map(|(n, at)| {
                let when = format!("2024:06:01 {at}:00");
                entry(&format!("party/{n}.jpg"), Some(&when), Meta::default())
            })
            .collect();
        entries.push(entry("later.jpg", Some("2024:06:02 10:00:00"), Meta::default()));
        let catalog = Catalog::new(entries, Albums::default());
        let events = catalog.overview().events;
        assert_eq!(events.len(), 1);
        let party = Collection::Event(events[0].first, events[0].last);
        assert_eq!(pick_in(&catalog, &party), ["4.jpg", "3.jpg", "2.jpg", "1.jpg", "0.jpg"]);
    }

    #[test]
    fn a_new_photo_joins_at_the_end_once() {
        let mut catalog = catalog();
        let before = catalog.len();
        let made = entry("Collages/Collage.jpg", Some("2001:01:01 00:00:00"), Meta::default());
        assert_eq!(catalog.add(made.clone()), Some(before));
        assert_eq!(catalog.add(made), None);
        assert_eq!(catalog.find(Path::new("Collages/Collage.jpg")), Some(before));
        let found = catalog.select(&Collection::All, &Query::parse("collage"), Sort::default());
        assert_eq!(found, [before]);
    }

    fn pick_in(catalog: &Catalog, collection: &Collection) -> Vec<String> {
        names(catalog, &catalog.select(collection, &Query::default(), Sort::default()))
    }

    #[test]
    fn places_are_named_from_a_gazetteer() {
        let mut catalog = catalog();
        let towns = vec![crate::places::Town {
            name: "Lutetia".into(),
            country: "Gaul".into(),
            latitude: 48.85,
            longitude: 2.35,
        }];
        catalog.name_places(&Gazetteer::new(towns));
        let named: Vec<_> = catalog.entries().iter().filter_map(|e| e.place_name.clone()).collect();
        assert_eq!(named, [PlaceName { city: "Lutetia".into(), country: "Gaul".into() }]);
    }

    #[test]
    fn looks_learned_later_find_look_alikes() {
        let entries =
            vec![entry("a.jpg", None, Meta::default()), entry("bb.jpg", None, Meta::default())];
        let mut catalog = Catalog::new(entries, Albums::default());
        assert!(catalog.duplicates().is_empty());
        let found: HashMap<_, _> = catalog
            .entries()
            .iter()
            .map(|e| (e.facts.content, VisualHash::from_bits(0x00FF_00FF_00FF_00FF)))
            .collect();
        assert_eq!(catalog.learn_looks(&found), 2);
        assert_eq!(catalog.learn_looks(&found), 0);
        assert_eq!(catalog.duplicates().len(), 2);
    }
}
