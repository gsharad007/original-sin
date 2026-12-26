//! What could not be saved, kept to be tried again: once another save goes
//! well, before the library is read or backed up, and as the window closes.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use sin_imaging::kept::Kept as _;
use sin_library::away::{self, Failed, Item};
use sin_library::organise::{Job, Outcome};

use super::{Kept, Save};
use crate::shell::library::family;

mod key;

use key::{Key, adds, is_gone, keys, name_of};

/// Every save that failed, by its library and what it is of, and why.
#[derive(Default)]
pub(in crate::shell) struct Unsaved {
    waiting: BTreeMap<Key, (Save, String)>,
    kept: usize,
}

impl Unsaved {
    pub(super) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Saves this, then what could not be saved before. Gives how many
    /// photos were saved, or why some were not.
    pub(in crate::shell::library) fn save(&mut self, job: Save) -> Result<usize, String> {
        let newer = keys(&job, 0);
        self.waiting.retain(|older, _| !newer.contains(older));
        if adds(&job) {
            self.retry();
        }
        self.attempt(job).inspect(|_| self.catch_up())
    }

    /// Saves what could not be before, for as long as that goes well.
    fn catch_up(&mut self) {
        while let Some((_, (job, _))) = self.waiting.pop_first()
            && self.attempt(job).is_ok()
        {}
    }

    /// Tries everything again.
    pub(super) fn retry(&mut self) {
        for (job, _) in std::mem::take(&mut self.waiting).into_values() {
            drop(self.attempt(job));
        }
    }

    fn attempt(&mut self, job: Save) -> Result<usize, String> {
        match job {
            Save::Meta(root, items, scans) => self.write_photos((&root, scans.as_ref()), &items),
            Save::Cache(cache, kept) => save_cache(cache.as_deref(), &kept).map(|()| 0),
            other => self.write_record(other),
        }
    }

    fn write_photos(
        &mut self,
        (root, scans): (&Path, Option<&PathBuf>),
        items: &[Item],
    ) -> Result<usize, String> {
        let failed = away::write(root, scans.map(PathBuf::as_path), items);
        let saved = told(items.len(), &failed);
        for (item, why) in failed {
            self.keep(Save::Meta(root.into(), vec![item], scans.cloned()), &why);
        }
        saved
    }

    fn write_record(&mut self, job: Save) -> Result<usize, String> {
        let saved = self.waits_behind(&job).map_or_else(|| record(&job), Err);
        saved.map(|()| 0).inspect_err(|why| self.keep(job, why))
    }

    /// What still waits to be saved in a library that this adds to, and
    /// why: saved later, that would undo it.
    fn waits_behind(&self, job: &Save) -> Option<String> {
        let (root, _) = keys(job, 0).pop().filter(|_| adds(job))?;
        let (what, why) = self.left_in(&root).into_iter().next()?;
        Some(format!("{}: {why}", what.display()))
    }

    fn keep(&mut self, job: Save, why: &str) {
        self.kept += 1;
        if let Some(key) = keys(&job, self.kept).pop() {
            self.waiting.insert(key, (job, why.to_owned()));
        }
    }

    /// Lets what waits go where its photos went, or go with them.
    pub(super) fn follow(&mut self, root: &Path, job: &Job, outcomes: &[Outcome]) {
        let done = outcomes.iter().filter(|(_, result)| result.is_ok());
        let done: HashSet<&Path> = done.map(|(photo, _)| photo.as_path()).collect();
        let stays = |item: &mut Item| !done.contains(&*item.0) || is_kept(item, job);
        for (save, why) in std::mem::take(&mut self.waiting).into_values() {
            self.keep(only(save, root, stays), &why);
        }
    }

    /// What is still not saved of a library, and why, but for photos that
    /// are gone from it.
    pub(in crate::shell) fn left_in(&self, library: &Path) -> Vec<(PathBuf, String)> {
        let here = self.waiting.iter().filter(|((root, _), _)| root == library);
        let left = here.filter(|((root, of), _)| !is_gone(root, of));
        let left = left.map(|((_, of), (_, why))| (name_of(of), format!("{UNSAVED}: {why}")));
        left.collect()
    }
}

const UNSAVED: &str = "the last changes could not be saved";

/// The save with only the photos of this library that stay.
fn only(save: Save, root: &Path, stays: impl Fn(&mut Item) -> bool) -> Save {
    match save {
        Save::Meta(library, mut items, scans) if library == root => {
            items.retain_mut(stays);
            Save::Meta(library, items, scans)
        }
        other => other,
    }
}

/// Whether what is said of a photo stays once the job is done, under the
/// name the photo has then.
fn is_kept(item: &mut Item, job: &Job) -> bool {
    rename(item, job);
    let (path, copy, _) = item;
    match job {
        Job::Relocate(_) => true,
        Job::Trash(_) => false,
        Job::Forget(copies) => !copies.iter().any(|(of, all)| of == path && all.contains(copy)),
    }
}

/// Gives a photo the name it has once the job is done.
fn rename((path, ..): &mut Item, job: &Job) {
    if let Job::Relocate(moves) = job
        && let Some((_, to)) = moves.iter().find(|(from, _)| from == path)
    {
        path.clone_from(to);
    }
}

fn record(job: &Save) -> Result<(), String> {
    let saved = match job {
        Save::Albums(root, albums) => sin_library::save_albums(root, albums),
        Save::Shares(root, shares) => sin_library::save_shares(root, shares),
        Save::Updates(root, updates) => family::keep(root, updates.clone()),
        Save::Gains(root, gains) => return sin_library::takeout::keep(root, gains),
        _ => Ok(()),
    };
    saved.map_err(|why| format!("albums: {why}"))
}

/// Saves what the cache keeps, which is not tried again, as the cache can
/// be made anew.
fn save_cache(cache: Option<&Path>, kept: &Kept) -> Result<(), String> {
    let Some(cache) = cache else { return Ok(()) };
    match kept {
        Kept::Things(things) => things.save(cache).map_err(|e| format!("what photos show: {e}")),
        Kept::Faces(faces) => faces.save(cache).map_err(|e| format!("faces: {e}")),
    }
}

/// How many photos were written, or which failed.
fn told(all: usize, failed: &[Failed]) -> Result<usize, String> {
    let Some(((first, ..), why)) = failed.first() else { return Ok(all) };
    let first = format!("{}: {why}", first.display());
    Err(if failed.len() == 1 { first } else { format!("{} photos, such as {first}", failed.len()) })
}
