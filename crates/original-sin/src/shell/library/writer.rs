use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

use sin_catalog::{Albums, Meta, Shares};
use sin_imaging::kept::Kept as _;
use sin_library::organise::{self, Job};
use sin_library::write_meta_of;

use crate::app::library::{edit, organise as organising};
use crate::shell::{Post, detach};

enum Write {
    Save(Save),
    Files(PathBuf, Job),
}

pub(super) enum Save {
    Meta(PathBuf, Vec<(PathBuf, u16, Meta)>),
    Albums(PathBuf, Albums),
    Shares(PathBuf, Shares),
    Cache(Option<PathBuf>, Kept),
    /// Details to write into photos, and the scan cache to keep their new
    /// hashes in.
    Into(PathBuf, crate::app::library::writeback::Items, Option<PathBuf>),
}

/// What is kept in the cache rather than beside the photos: the models'
/// guesses, as the user corrected them.
pub(in crate::shell) enum Kept {
    Things(sin_library::things::Things),
    Faces(sin_library::faces::Faces),
}

/// Where binned files go: the system trash, or a stand-in under test.
type Binner = fn(&[PathBuf]) -> Result<(), String>;

/// Writes sidecars and albums, and moves files, one after another on a
/// thread of its own, so quick successive edits of one photo land in order
/// and a sidecar write never races the move of its photo.
pub(in crate::shell) struct Writer {
    jobs: Sender<Write>,
}

impl Writer {
    pub(in crate::shell) fn start(post: Post) -> Self {
        Self::binning(post, organise::system_trash)
    }

    pub(in crate::shell) fn binning(post: Post, bin: Binner) -> Self {
        let (jobs, inbox) = channel::<Write>();
        detach(move || {
            for job in inbox {
                write(job, &post, bin);
            }
        });
        Self { jobs }
    }

    pub(in crate::shell) fn organise(&self, root: PathBuf, job: Job) {
        drop(self.jobs.send(Write::Files(root, job)));
    }

    pub(in crate::shell) fn write(&self, root: PathBuf, items: Vec<(PathBuf, u16, Meta)>) {
        drop(self.jobs.send(Write::Save(Save::Meta(root, items))));
    }

    pub(in crate::shell) fn albums(&self, root: PathBuf, albums: Albums) {
        drop(self.jobs.send(Write::Save(Save::Albums(root, albums))));
    }

    pub(in crate::shell) fn shares(&self, root: PathBuf, shares: Shares) {
        drop(self.jobs.send(Write::Save(Save::Shares(root, shares))));
    }

    /// Writes details into the photos themselves.
    pub(in crate::shell) fn write_into(
        &self,
        root: PathBuf,
        items: crate::app::library::writeback::Items,
        scans: Option<PathBuf>,
    ) {
        drop(self.jobs.send(Write::Save(Save::Into(root, items, scans))));
    }

    /// Saves corrected guesses into the cache, if there is one.
    pub(in crate::shell) fn cache(&self, kept: Kept, cache: Option<PathBuf>) {
        drop(self.jobs.send(Write::Save(Save::Cache(cache, kept))));
    }
}

/// Writes each photo's details into it, going on past any that fail, and
/// says which failed.
fn write_into(
    root: &Path,
    items: &crate::app::library::writeback::Items,
    scans: Option<&Path>,
) -> Result<usize, String> {
    let failed: Vec<String> = items
        .iter()
        .filter_map(|(path, first, meta)| {
            sin_library::writeback::write_into(root, path, meta, (*first, scans)).err()
        })
        .collect();
    match failed.as_slice() {
        [] => Ok(items.len()),
        [one] => Err(format!("into the photo {one}")),
        [first, rest @ ..] => Err(format!("into {} photos, such as {first}", rest.len() + 1)),
    }
}

/// Saves the albums, or the shared albums, in the library.
fn save_record(job: Save) -> Result<usize, String> {
    let saved = match job {
        Save::Albums(root, albums) => sin_library::save_albums(&root, &albums),
        Save::Shares(root, shares) => sin_library::save_shares(&root, &shares),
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
        Write::Save(job) => post.send(edit::Msg::Saved(save(job))),
    }
}

pub(super) fn save(job: Save) -> Result<usize, String> {
    match job {
        Save::Meta(root, items) => {
            for (relative, copy, meta) in &items {
                write_meta_of(&root, relative, *copy, meta)
                    .map_err(|e| format!("{}: {e}", relative.display()))?;
            }
            Ok(items.len())
        }
        records @ (Save::Albums(..) | Save::Shares(..)) => save_record(records),
        Save::Into(root, items, scans) => write_into(&root, &items, scans.as_deref()),
        Save::Cache(None, _) => Ok(0),
        Save::Cache(Some(cache), Kept::Things(things)) => {
            things.save(&cache).map(|()| 0).map_err(|e| format!("what photos show: {e}"))
        }
        Save::Cache(Some(cache), Kept::Faces(faces)) => {
            faces.save(&cache).map(|()| 0).map_err(|e| format!("faces: {e}"))
        }
    }
}
