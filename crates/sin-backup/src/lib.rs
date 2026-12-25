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

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use sin_engine::Cancel;
use walkdir::WalkDir;

mod restore;
mod rewrites;

pub use restore::{Found, KEPT_FOLDER, Lot, Way, bring_back, compare, housed};
use rewrites::Rewrites;

/// The way to stop the work, and what is told how far it has got.
pub type Watched<'a> = (&'a Cancel, &'a dyn Fn(usize, usize));

/// The backup's own folder, which is never copied into itself.
pub const OWN_FOLDER: &str = ".original-sin-backup";

/// Where folders added to the library from elsewhere go in the backup.
pub const OTHER_FOLDERS: &str = "Other folders";

/// The ending of a copy still being written and checked.
const PARTIAL: &str = "partial-backup";

/// The ending of a photo that an import has not copied whole yet.
const HALF_IMPORTED: &str = "original-sin-partial";

/// How far apart two file times may be and still count as the same: FAT
/// disks keep times to two seconds.
const SAME_TIME: Duration = Duration::from_secs(2);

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

/// Backs the library up, file by file, until done or stopped: its own
/// folder, then the `others` added to it. One not there, such as a disk
/// not plugged in, is named in the summary as not backed up.
///
/// # Errors
///
/// Fails with the reason when the backup folder is refused or a file cannot be copied or
/// checked.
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
    let all = each(files, (cancel, report), |(at, relative)| {
        let Some((from, to)) = places.get(at) else { return };
        let place = Plan { library: from, backup: to, ..plan };
        let outcome = back_up_one(rewrites.plan(place, &relative), &relative);
        summary.count(shown((at, from), relative), outcome);
    });
    summary.stopped = !all;
    rewrites.compared(&summary);
    Ok(summary)
}

/// Does it to each file in turn, until stopped; whether it was not.
fn each<T>(files: Vec<T>, (cancel, report): Watched<'_>, mut work: impl FnMut(T)) -> bool {
    let (total, mut finished) = (files.len(), 0);
    for (file, done) in files.into_iter().zip(1..).take_while(|_| !cancel.is_requested()) {
        work(file);
        report(done, total);
        finished = done;
    }
    finished == total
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

const NO_ROOM: &str = "the backup disk has no room for it";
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
    files.retain(|relative| !is_partial(relative));
    files.sort();
    (files, unlisted)
}

fn is_partial(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == PARTIAL || extension == HALF_IMPORTED)
}

enum Done {
    Added,
    Replaced,
    Unchanged,
}

fn back_up_one(plan: Plan<'_>, relative: &Path) -> Result<Done, String> {
    let (source, target) = (plan.library.join(relative), plan.backup.join(relative));
    let replaced = plan.backup.join(OWN_FOLDER).join("replaced");
    renew((&source, &target), plan.deep, || free_place(&replaced, plan.stamp, relative))
}

/// Makes `target` a checked copy of `source`, unless it is one already;
/// deep, by comparing them. What was there is kept at `aside`.
fn renew(
    (source, target): (&Path, &Path),
    deep: bool,
    aside: impl FnOnce() -> PathBuf,
) -> Result<Done, String> {
    let read = |e: io::Error| e.to_string();
    let facts = fs::metadata(source).map_err(read)?;
    let Ok(there) = fs::metadata(target) else {
        copy_checked(source, target, &facts)?;
        return Ok(Done::Added);
    };
    if same_file(&facts, &there) && (!deep || same_content(source, target)?) {
        return Ok(Done::Unchanged);
    }
    let aside = aside();
    set_aside((target, &there), &aside)?;
    copy_checked(source, target, &facts).inspect_err(|_| drop(fs::rename(&aside, target)))?;
    Ok(Done::Replaced)
}

/// Whether the two have the same size and, near enough, the same time.
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    let near = match (a.modified(), b.modified()) {
        (Ok(a), Ok(b)) => {
            a.duration_since(b).or_else(|_| b.duration_since(a)).is_ok_and(|gap| gap <= SAME_TIME)
        }
        _ => false,
    };
    a.len() == b.len() && near
}

/// Whether the backup's copy holds what the library's file does. A copy
/// that cannot be read, as on a disk going bad, does not.
fn same_content(source: &Path, copy: &Path) -> Result<bool, String> {
    let ours = hash_file(source)?;
    Ok(hash_file(copy).is_ok_and(|theirs| theirs == ours))
}

/// Where to keep the earlier copy of a file: in the folder for this time
/// in `replaced`, or one numbered after it while an earlier copy is there.
fn free_place(replaced: &Path, stamp: &str, relative: &Path) -> PathBuf {
    let numbered = (2..=u32::MAX).map(|n| format!("{stamp} ({n})"));
    let mut places = std::iter::once(stamp.to_owned())
        .chain(numbered)
        .map(|folder| replaced.join(folder).join(relative));
    places
        .find(|place| fs::symlink_metadata(place).is_err())
        .unwrap_or_else(|| replaced.join(stamp).join(relative))
}

/// Moves what is at `target` out of the way, keeping it; copied when it
/// cannot be moved, as from one disk to another.
fn set_aside((target, facts): (&Path, &fs::Metadata), aside: &Path) -> Result<(), String> {
    if let Some(folder) = aside.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fs::rename(target, aside)
        .or_else(|_| copy_checked(target, aside, facts))
        .map_err(|e| format!("its earlier copy could not be kept: {e}"))
}

/// Copies under a temporary name, reads the copy back to compare it by
/// hash with what was read, gives it the original's time, then names it.
fn copy_checked(source: &Path, target: &Path, facts: &fs::Metadata) -> Result<(), String> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fits(target, facts.len())?;
    let partial = partial_name(target);
    let result = write_copy(source, &partial, facts.modified().ok())
        .and_then(|read| verify(&partial, read))
        .and_then(|()| fs::rename(&partial, target).map_err(|e| e.to_string()));
    if result.is_err() {
        drop(fs::remove_file(&partial));
    }
    result
}

/// Fails when the disk says it has less free than so many bytes.
fn fits(target: &Path, bytes: u64) -> Result<(), String> {
    let free = target.parent().and_then(sin_engine::free_space);
    if free.is_none_or(|free| free >= bytes) { Ok(()) } else { Err(NO_ROOM.to_owned()) }
}

fn partial_name(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(PARTIAL);
    target.with_file_name(name)
}

/// Writes the copy, returning the hash of what was read from the source.
fn write_copy(
    source: &Path,
    partial: &Path,
    time: Option<SystemTime>,
) -> Result<blake3::Hash, String> {
    let fail = |e: io::Error| e.to_string();
    let mut input = File::open(source).map_err(fail)?;
    let mut output = File::create(partial).map_err(fail)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let count = input.read(&mut buffer).map_err(fail)?;
        if count == 0 {
            break;
        }
        let read = buffer.get(..count).unwrap_or_default();
        hasher.update(read);
        output.write_all(read).map_err(fail)?;
    }
    if let Some(time) = time {
        output.set_modified(time).map_err(fail)?;
    }
    output.sync_all().map_err(fail)?;
    Ok(hasher.finalize())
}

/// Reads the copy back and compares it with what was read from the source.
fn verify(copy: &Path, read: blake3::Hash) -> Result<(), String> {
    if hash_file(copy)? == read {
        Ok(())
    } else {
        Err("the copy read back differently, so it was not kept".to_owned())
    }
}

fn hash_file(path: &Path) -> Result<blake3::Hash, String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
    Ok(hasher.finalize())
}

#[cfg(test)]
mod tests;
