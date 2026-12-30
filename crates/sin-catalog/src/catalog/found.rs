//! What is found by going through every photo, kept until a change to the
//! photos could make it different: finding it again after each star given
//! would hold up a large library. A photo that goes takes only what it was
//! part of with it.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use foldhash::HashSet;

use super::Catalog;
use crate::copies::Copies;
use crate::entry::Entry;
use crate::events::{self, Event};
use crate::held::Held;
use crate::meta::Meta;
use crate::quality;
use crate::stacks::Stacks;
use crate::timeline::{self, Taken};
use crate::trips::{self, Trip};

#[derive(Clone, Debug, Default)]
pub(super) struct Found {
    pub(super) copies: OnceLock<Copies>,
    stacks: OnceLock<Stacks>,
    /// The stacks as they were, and the folders whose files have changed
    /// since.
    outdated: Option<(Stacks, HashSet<PathBuf>)>,
    pub(super) taken: OnceLock<Vec<Taken>>,
    pub(super) bursts: OnceLock<Vec<Vec<usize>>>,
    events: OnceLock<Vec<Event>>,
    trips: OnceLock<Vec<Trip>>,
}

impl Found {
    /// Finds the events again when next asked, as when a virtual copy, which
    /// they alone count, came.
    pub(super) fn forget_events(&mut self) {
        self.events.take();
        self.taken.take();
    }

    /// Finds the events and trips again when next asked, as when photos
    /// changed their place alone.
    pub(super) fn forget_outings(&mut self) {
        self.events.take();
        self.trips.take();
    }

    /// Finds again what hangs on when photos in these folders were taken,
    /// but for the events and trips.
    fn retimed(&mut self, folders: Vec<PathBuf>) {
        if !folders.is_empty() {
            self.restack(folders);
            self.taken.take();
            self.bursts.take();
        }
    }

    /// Finds the stacks of these folders again when next asked, as when
    /// files there came, went or changed their names or times.
    pub(super) fn restack(&mut self, folders: impl IntoIterator<Item = PathBuf>) {
        if let Some(stacks) = self.stacks.take() {
            self.outdated = Some((stacks, HashSet::default()));
        }
        if let Some((_, outdated)) = &mut self.outdated {
            outdated.extend(folders);
        }
    }
}

/// What `cell` keeps, found first if that is nothing yet.
///
/// It is found before the cell is locked: that takes every core, and a core
/// that has to wait takes up other work, which may ask for the same thing
/// and would then wait for itself.
pub(super) fn found_once<T>(cell: &OnceLock<T>, find: impl FnOnce() -> T) -> &T {
    if let Some(found) = cell.get() {
        return found;
    }
    let found = find();
    cell.get_or_init(|| found)
}

fn held<T>(found: Option<T>) -> OnceLock<T> {
    found.map(OnceLock::from).unwrap_or_default()
}

/// When each photo was taken, as `moved` says where it is now, without those
/// that are gone.
fn on_time(taken: Vec<Taken>, moved: impl Fn(usize) -> Option<usize>) -> Vec<Taken> {
    taken.into_iter().filter_map(|(taken, at)| Some((taken, moved(at)?))).collect()
}

/// The bursts as `moved` says where each photo is now; none if one lost any.
fn whole(
    bursts: Vec<Vec<usize>>,
    moved: impl Fn(usize) -> Option<usize>,
) -> Option<Vec<Vec<usize>>> {
    bursts.into_iter().map(|burst| burst.into_iter().map(&moved).collect()).collect()
}

impl Catalog {
    /// The groups of copies and of look-alikes; a virtual copy is no copy
    /// of its photo.
    pub fn copies(&self) -> &Copies {
        found_once(&self.found.copies, || self.find_copies())
    }

    /// RAW+JPEG pairs and Live Photos, by position.
    pub fn stacks(&self) -> &Stacks {
        found_once(&self.found.stacks, || match &self.found.outdated {
            Some((stacks, folders)) => stacks.again_in(&self.entries, folders),
            None => Stacks::find(&self.entries),
        })
    }

    /// When each photo was taken, in order.
    pub(super) fn timeline(&self) -> &[Taken] {
        found_once(&self.found.taken, || timeline::of(&self.entries)).as_slice()
    }

    /// Runs of photos taken one after another by one camera.
    pub fn bursts(&self) -> &[Vec<usize>] {
        found_once(&self.found.bursts, || quality::bursts(&self.entries, self.timeline()))
            .as_slice()
    }

    /// The best photo of each burst whose photos were all judged. Unless
    /// pairs are taken `apart`, a file kept with a photo is left out.
    pub fn best_of_bursts(&self, apart: bool) -> BTreeSet<usize> {
        let counts = |at: &usize| apart || self.stacks().cover_of(*at).is_none();
        let bursts = self.bursts().iter();
        let bursts = bursts.map(|burst| burst.iter().copied().filter(counts).collect::<Vec<_>>());
        bursts.filter_map(|burst| quality::best_of(&burst, &self.entries)).collect()
    }

    /// The events among the photos, oldest first.
    pub fn events(&self) -> &[Event] {
        found_once(&self.found.events, || events::find(&self.entries, self.timeline())).as_slice()
    }

    /// The trips among the photos, oldest first.
    pub fn trips(&self) -> &[Trip] {
        found_once(&self.found.trips, || trips::find(&self.entries, self.timeline())).as_slice()
    }

    /// Finds again when next asked what hangs on when and where these photos
    /// were taken, now that this is no longer what is said of them. No copy
    /// is told by what the user said of that.
    pub(super) fn follow_up(&mut self, changed: &[(usize, Held<Meta>)]) {
        let told = changed.iter().filter_map(|(at, was)| Some((self.entries.get(*at)?, was)));
        let is_moved = told.clone().any(|(now, was)| now.meta.place != was.place);
        let retimed = told.filter(|(now, was)| now.meta.taken != was.taken);
        let folders: Vec<PathBuf> = retimed.map(|(now, _)| now.folder().to_path_buf()).collect();
        if is_moved || !folders.is_empty() {
            self.found.forget_outings();
        }
        self.found.retimed(folders);
    }

    /// Keeps the stacks, copies and bursts the photos taken out of these
    /// places had no part in, and has the others found again.
    pub(super) fn close_up(&mut self, gone: &[usize], removed: &[Entry]) {
        let was = std::mem::take(&mut self.found);
        let moved = |at: usize| gone.binary_search(&at).err().map(|before| at - before);
        // WHY: a raw file whose photo went is a photo of its own from now on
        let parts = |stacks: &Stacks| stacks.are_parted(|at| moved(at).is_none());
        let copies = was.copies.into_inner().filter(|_| !was.stacks.get().is_none_or(parts));
        self.found.stacks = held(was.stacks.into_inner().map(|stacks| stacks.moved(moved)));
        self.found.restack(removed.iter().map(|entry| entry.folder().to_path_buf()));
        self.found.copies = held(copies.map(|copies| self.moved_copies(copies, moved)));
        self.found.taken = held(was.taken.into_inner().map(|taken| on_time(taken, moved)));
        self.found.bursts = held(was.bursts.into_inner().and_then(|bursts| whole(bursts, moved)));
    }

    /// Finds everything again when next asked, as when photos came or
    /// learned what they look like.
    pub(super) fn forget_found(&mut self) {
        self.found = Found::default();
    }
}
