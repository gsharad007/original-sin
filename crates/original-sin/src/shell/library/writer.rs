mod details;

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use sin_catalog::{Albums, Shares};
use sin_core::Gains;
use sin_imaging::kept::Kept as _;
use sin_library::away::Item;
use sin_library::organise::{self, Job};

use crate::app::library::family::Update;
use crate::app::library::writeback::Items;
use crate::app::library::{edit, organise as organising};
use crate::shell::Post;

enum Write {
    Save(Save),
    Files(PathBuf, Job),
    /// Work to start once everything before it is on disk.
    Then(Box<dyn FnOnce() + Send>),
}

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
    /// Details to write into photos, and the scan cache to keep their new
    /// hashes in.
    Into(PathBuf, Items, Option<PathBuf>),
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
        let thread = thread::spawn(move || {
            for job in inbox {
                write(job, &post, bin);
            }
        });
        Self { jobs: Some(jobs), thread: Some(thread) }
    }

    fn give(&self, job: Write) {
        if let Some(jobs) = &self.jobs {
            drop(jobs.send(job));
        }
    }

    /// Starts work that reads the library once everything given before it
    /// is on disk.
    pub(in crate::shell) fn then(&self, start: impl FnOnce() + Send + 'static) {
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

    pub(in crate::shell) fn organise(&self, root: PathBuf, job: Job) {
        self.give(Write::Files(root, job));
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

    /// Writes details into the photos themselves.
    pub(in crate::shell) fn write_into(&self, (root, scans): Place, items: Items) {
        self.give(Write::Save(Save::Into(root, items, scans)));
    }

    /// Saves corrected guesses into the cache, if there is one.
    pub(in crate::shell) fn cache(&self, kept: Kept, cache: Option<PathBuf>) {
        self.give(Write::Save(Save::Cache(cache, kept)));
    }
}

/// Saves the albums, or the shared albums, in the library.
fn save_record(job: Save) -> Result<usize, String> {
    let saved = match job {
        Save::Albums(root, albums) => sin_library::save_albums(&root, &albums),
        Save::Shares(root, shares) => sin_library::save_shares(&root, &shares),
        Save::Updates(root, updates) => super::family::keep(&root, updates),
        _ => Ok(()),
    };
    saved.map(|()| 0).map_err(|e| format!("albums: {e}"))
}

/// Does one write the writer was given, and says how it went.
fn write(job: Write, post: &Post, bin: Binner) {
    match job {
        Write::Files(root, job) => {
            post.send(organising::Msg::Done(organise::carry_out(&root, &job, &bin)));
        }
        Write::Then(start) => start(),
        Write::Save(job) => post.send(edit::Msg::Saved(save(job))),
    }
}

pub(super) fn save(job: Save) -> Result<usize, String> {
    match job {
        Save::Meta(root, items, scans) => details::write_beside(&root, scans.as_deref(), &items),
        records @ (Save::Albums(..) | Save::Shares(..) | Save::Updates(..)) => save_record(records),
        Save::Gains(root, gains) => sin_library::takeout::keep(&root, &gains).map(|()| 0),
        Save::Into(root, items, scans) => details::write_into(&root, &items, scans.as_deref()),
        Save::Cache(None, _) => Ok(0),
        Save::Cache(Some(cache), Kept::Things(things)) => {
            things.save(&cache).map(|()| 0).map_err(|e| format!("what photos show: {e}"))
        }
        Save::Cache(Some(cache), Kept::Faces(faces)) => {
            faces.save(&cache).map(|()| 0).map_err(|e| format!("faces: {e}"))
        }
    }
}

#[cfg(test)]
mod tests;
