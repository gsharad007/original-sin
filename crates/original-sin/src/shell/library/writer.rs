mod unsaved;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use sin_catalog::{Albums, Shares};
use sin_core::Gains;
use sin_library::away::Item;
use sin_library::organise::{self, Job};

use crate::app::library::family::Update;
use crate::app::library::{edit, organise as organising};
use crate::shell::Post;
pub(in crate::shell) use unsaved::Unsaved;

enum Write {
    Save(Save),
    Files(Place, Job),
    /// Work to start once everything before it is on disk, but for what
    /// cannot be saved.
    Then(Start),
}

type Start = Box<dyn FnOnce(&Unsaved) + Send>;

pub(super) enum Save {
    /// Sidecars, and the scan cache that knows the added folders.
    Meta(PathBuf, Vec<Item>, Option<PathBuf>),
    Albums(PathBuf, Albums),
    Shares(PathBuf, Shares),
    /// What updating shared albums did in a library not open now.
    Updates(PathBuf, Vec<Update>),
    /// What an import brought besides photos.
    Gains(PathBuf, Gains),
    Cache(Option<PathBuf>, Kept),
}

/// What is kept in the cache rather than beside the photos: the models'
/// guesses, as the user corrected them.
pub(in crate::shell) enum Kept {
    Things(sin_sight::things::Things),
    Faces(sin_sight::faces::Faces),
}

/// A library's folder, and the scan cache if there is one.
type Place = (PathBuf, Option<PathBuf>);

/// Where binned files go: the system trash, or a stand-in under test.
type Binner = fn(&[PathBuf]) -> Result<(), String>;

/// Writes sidecars and albums, and moves files, one after another on a
/// thread of its own, so quick successive edits of one photo land in order
/// and a sidecar write never races the move of its photo.
///
/// Dropping it, as closing the window does, waits until all is written.
pub(in crate::shell) struct Writer {
    /// None only once it is being dropped.
    jobs: Option<Sender<Write>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

impl Writer {
    pub(in crate::shell) fn start(post: Post) -> Self {
        Self::binning(post, organise::system_trash)
    }

    pub(in crate::shell) fn binning(post: Post, bin: Binner) -> Self {
        let (jobs, inbox) = channel::<Write>();
        let thread = thread::spawn(move || write_all(inbox, (&post, bin)));
        Self { jobs: Some(jobs), thread: Some(thread) }
    }

    fn give(&self, job: Write) {
        if let Some(jobs) = &self.jobs {
            drop(jobs.send(job));
        }
    }

    /// Starts work that reads the library once everything given before it
    /// is on disk, telling it what cannot be saved.
    pub(in crate::shell) fn then(&self, start: impl FnOnce(&Unsaved) + Send + 'static) {
        self.give(Write::Then(Box::new(start)));
    }

    /// Keeps what updating shared albums did in a library not open now.
    pub(in crate::shell) fn updates(&self, root: PathBuf, updates: Vec<Update>) {
        self.give(Write::Save(Save::Updates(root, updates)));
    }

    /// Keeps the albums, people and favourites an import brought.
    pub(in crate::shell) fn gains(&self, root: PathBuf, gains: Gains) {
        self.give(Write::Save(Save::Gains(root, gains)));
    }

    pub(in crate::shell) fn organise(&self, place: Place, job: Job) {
        self.give(Write::Files(place, job));
    }

    /// Writes what is said of photos beside them.
    pub(in crate::shell) fn write(&self, (root, scans): Place, items: Vec<Item>) {
        self.give(Write::Save(Save::Meta(root, items, scans)));
    }

    pub(in crate::shell) fn albums(&self, root: PathBuf, albums: Albums) {
        self.give(Write::Save(Save::Albums(root, albums)));
    }

    pub(in crate::shell) fn shares(&self, root: PathBuf, shares: Shares) {
        self.give(Write::Save(Save::Shares(root, shares)));
    }

    /// Saves corrected guesses into the cache, if there is one.
    pub(in crate::shell) fn cache(&self, kept: Kept, cache: Option<PathBuf>) {
        self.give(Write::Save(Save::Cache(cache, kept)));
    }
}

/// Does all the writer is given, until it is dropped.
fn write_all(inbox: Receiver<Write>, with: (&Post, Binner)) {
    let mut unsaved = Unsaved::default();
    for job in inbox {
        let waited = !unsaved.is_empty();
        write(job, &mut unsaved, with);
        tell_saved(waited && unsaved.is_empty(), with.0);
    }
    unsaved.retry();
}

/// Does one write the writer was given, and says how it went.
fn write(job: Write, unsaved: &mut Unsaved, with: (&Post, Binner)) {
    match job {
        Write::Files(place, job) => organise((&place, &job), unsaved, with),
        Write::Then(start) => start_after(start, unsaved),
        Write::Save(job) => with.0.send(edit::Msg::Saved(unsaved.save(job))),
    }
}

/// Says so once what waited to be saved is.
fn tell_saved(is_all: bool, post: &Post) {
    if is_all {
        post.send(edit::Msg::SavedAfterAll);
    }
}

fn organise(
    ((root, scans), job): (&Place, &Job),
    unsaved: &mut Unsaved,
    (post, bin): (&Post, Binner),
) {
    unsaved.retry();
    let outcomes = organise::carry_out(root, job, &bin);
    // WHY: files not known by their new places are only read again
    let _known = scans.as_ref().map(|scans| organise::remember((root, scans), job, &outcomes));
    unsaved.follow(root, job, &outcomes);
    post.send(organising::Msg::Done(outcomes));
}

fn start_after(start: Start, unsaved: &mut Unsaved) {
    unsaved.retry();
    start(unsaved);
}

#[cfg(test)]
mod tests;
