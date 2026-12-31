//! A verified backup of the library in another folder, usually on another
//! disk.
//!
//! Every file in the library is copied to the same place in the backup,
//! unless a copy of the same size and time is already there; a file this
//! app wrote details into since is compared by hash. Each copy is
//! read back and compared by hash with what was read from the library
//! before it counts, and is written under a temporary name until then.
//!
//! Nothing is ever deleted from the backup. A file removed from the
//! library stays backed up. When a file changed, the backup's earlier copy
//! is moved to `.original-sin-backup/replaced/<when>/` first, so a photo
//! damaged in the library cannot silently replace a good copy.
//!
//! Folders added to the library from elsewhere are backed up the same way,
//! each under `Other folders` by its full path: `D:\Photos` goes to
//! `Other folders/D/Photos`.
#![forbid(unsafe_code)]

use std::path::{Component, Path, PathBuf};

use sin_engine::{Cancel, Unfinished, is_unfinished, several};
use walkdir::WalkDir;

mod copying;
mod disk;
mod restore;
mod rewrites;

use copying::{Done, free_place, renew};
use disk::Disk;
pub use restore::{Found, KEPT_FOLDER, Lot, Order, Way, bring_back, compare, housed};
use rewrites::Rewrites;

/// The way to stop the work, and what is told how far it has got.
pub type Watched<'a> = (&'a Cancel, &'a dyn Fn(usize, usize));

/// The backup's own folder, which is never copied into itself.
pub const OWN_FOLDER: &str = ".original-sin-backup";

/// Where folders added to the library from elsewhere go in the backup.
pub const OTHER_FOLDERS: &str = "Other folders";

/// How a backup went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Files new to the backup.
    pub added: usize,
    /// Files that had changed, whose earlier copies were kept aside.
    pub replaced: usize,
    /// Files already backed up.
    pub unchanged: usize,
    /// Files that could not be backed up, with why.
    pub failed: Vec<(PathBuf, String)>,
    /// Whether it was stopped before the end.
    pub stopped: bool,
    /// Whether the backup folder went away before the end, as when a network
    /// disk drops out. What was copied by then counts, and the next backup
    /// carries on from there.
    pub lost: bool,
}

/// What to back up, where to, and how.
#[derive(Clone, Copy, Debug)]
pub struct Plan<'a> {
    /// The library's folder.
    pub library: &'a Path,
    /// The folder the copy is kept in.
    pub backup: &'a Path,
    /// When, as a folder name, for the earlier copies of changed files.
    pub stamp: &'a str,
    /// Also compare every copy already there, by hash, with the library.
    pub deep: bool,
    /// The scan cache, which says which files an earlier version wrote into, if any.
    pub scans: Option<&'a Path>,
}

/// Backs the library up, a few files at once, until done or stopped: its own
/// folder, then the `others` added to it. One not there, such as a disk
/// not plugged in, is named in the summary as not backed up.
///
/// # Errors
///
/// Fails with the reason when the backup folder is refused or takes no
/// files.
pub fn back_up(
    plan: Plan<'_>,
    others: &[PathBuf],
    cancel: &Cancel,
    report: &dyn Fn(usize, usize),
) -> Result<Summary, String> {
    let Folders { places, missing } = places(plan, others)?;
    let mut summary = Summary::default();
    summary.failed.extend(missing.into_iter().map(|folder| (folder, NOT_THERE.to_owned())));
    let files = all_files(&places, &mut summary);
    let rewrites = Rewrites::load(plan);
    let disk = Disk::holding(plan.backup)?;
    let unfinished = Unfinished::begun(plan.backup, disk.own());
    let one = |unfinished: &mut Unfinished, (at, relative): &(usize, PathBuf)| {
        // WHY: where a disk was mounted there may be an empty folder, which must not be filled
        let (from, to) = places.get(*at).filter(|_| !disk.is_gone())?;
        let place = Plan { library: from, backup: to, ..plan };
        let outcome = back_up_one(rewrites.plan(place, relative), relative, unfinished);
        (!disk.is_gone()).then(|| (shown((*at, from), relative.clone()), outcome))
    };
    let done = each(&files, (cancel, report), || unfinished.beside(), one);
    (summary.stopped, summary.lost) = (done.len() < files.len(), disk.was_gone());
    done.into_iter().flatten().for_each(|(file, outcome)| summary.count(file, outcome));
    rewrites.compared(&summary);
    Ok(summary)
}

/// Does it to the files, a few at once, until stopped: what came of each,
/// in their order, those not begun left out. Each thread has what `begin`
/// gives it.
fn each<I: Sync, W, T: Send>(
    files: &[I],
    (cancel, report): Watched<'_>,
    begin: impl Fn() -> W + Sync,
    work: impl Fn(&mut W, &I) -> T + Sync,
) -> Vec<T> {
    let (is_over, tell) = (|| cancel.is_requested(), |done| report(done, files.len()));
    several(files, (&is_over, &tell), begin, work)
}

/// Every file of each folder, with which folder it is in; what could not
/// be listed is counted as not backed up.
fn all_files(places: &[(PathBuf, PathBuf)], summary: &mut Summary) -> Vec<(usize, PathBuf)> {
    let mut files = Vec::new();
    for (at, (from, _)) in places.iter().enumerate() {
        let (found, unlisted) = library_files(from);
        files.extend(found.into_iter().map(|file| (at, file)));
        let failed = unlisted.into_iter().map(|(path, why)| (shown((at, from), path), why));
        summary.failed.extend(failed);
    }
    files
}

/// How a file is told of: by its path in the library's own folder, or its
/// full one in another.
fn shown((at, from): (usize, &Path), path: PathBuf) -> PathBuf {
    if at == 0 { path } else { from.join(path) }
}

impl Summary {
    fn count(&mut self, file: PathBuf, outcome: Result<Done, String>) {
        match outcome {
            Ok(Done::Added) => self.added += 1,
            Ok(Done::Replaced) => self.replaced += 1,
            Ok(Done::Unchanged) => self.unchanged += 1,
            Err(why) => self.failed.push((file, why)),
        }
    }
}

/// Each folder to back up with where it goes, the library's own first,
/// and the added folders that are not there.
struct Folders {
    places: Vec<(PathBuf, PathBuf)>,
    missing: Vec<PathBuf>,
}

fn places(plan: Plan<'_>, others: &[PathBuf]) -> Result<Folders, String> {
    check_places(plan.library, plan.backup)?;
    let (present, missing): (Vec<PathBuf>, Vec<PathBuf>) =
        others.iter().cloned().partition(|folder| folder.is_dir());
    for folder in &present {
        check_places(folder, plan.backup)?;
    }
    let own = (plan.library.to_path_buf(), plan.backup.to_path_buf());
    let added = present.into_iter().map(|folder| {
        let to = place_of(plan.backup, &folder);
        (folder, to)
    });
    Ok(Folders { places: std::iter::once(own).chain(added).collect(), missing })
}

const NOT_THERE: &str = "the folder is not there: plug its disk in to back it up";

/// Where a folder added to the library goes in the backup: under
/// [`OTHER_FOLDERS`], by its full path, with a drive or share named by its
/// letters and digits alone.
#[must_use]
pub fn place_of(backup: &Path, folder: &Path) -> PathBuf {
    let parts = folder.components().filter_map(|part| match part {
        Component::Prefix(prefix) => {
            let name = prefix.as_os_str().to_string_lossy();
            Some(name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().into())
        }
        Component::Normal(name) => Some(name.to_os_string()),
        _ => None,
    });
    parts.fold(backup.join(OTHER_FOLDERS), |path, part| path.join(part))
}

/// Refuses a backup folder that is missing, or that is inside the library
/// or holds it, which would copy the backup into itself.
///
/// # Errors
///
/// Fails with the reason when the folder is refused.
pub fn check_places(library: &Path, backup: &Path) -> Result<(), String> {
    let library = library.canonicalize().map_err(|e| format!("The library cannot be read: {e}"))?;
    let backup =
        backup.canonicalize().map_err(|e| format!("The backup folder cannot be reached: {e}"))?;
    if backup.starts_with(&library) || library.starts_with(&backup) {
        return Err("The backup folder must be outside the library, and not hold it.".to_owned());
    }
    Ok(())
}

/// Every file in the library, as paths inside it, in a steady order, and
/// the folders and files that could not be listed, with why.
fn library_files(library: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let inside = |path: &Path| path.strip_prefix(library).unwrap_or(path).to_path_buf();
    let (mut files, mut unlisted) = (Vec::new(), Vec::new());
    for found in WalkDir::new(library).follow_links(false) {
        match found {
            Ok(entry) if entry.file_type().is_file() => files.push(inside(entry.path())),
            Ok(_) => {}
            Err(why) => {
                let path = why.path().map(inside).unwrap_or_default();
                unlisted.push((path, format!("it could not be listed: {why}")));
            }
        }
    }
    files.retain(|relative| !is_unfinished(relative));
    files.sort();
    (files, unlisted)
}

fn back_up_one(plan: Plan<'_>, relative: &Path, unfinished: &Unfinished) -> Result<Done, String> {
    let (source, target) = (plan.library.join(relative), plan.backup.join(relative));
    let replaced = plan.backup.join(OWN_FOLDER).join("replaced");
    let how = (plan.deep, unfinished);
    renew((&source, &target), how, || free_place(&replaced, plan.stamp, relative))
}

#[cfg(test)]
mod tests;
