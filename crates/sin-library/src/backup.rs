//! A verified backup of the library in another folder, usually on another
//! disk.
//!
//! Every file in the library is copied to the same place in the backup,
//! unless a copy of the same size and time is already there. Each copy is
//! read back and compared by hash with what was read from the library
//! before it counts, and is written under a temporary name until then.
//!
//! Nothing is ever deleted from the backup. A file removed from the
//! library stays backed up. When a file changed, the backup's earlier copy
//! is moved to `.original-sin-backup/replaced/<when>/` first, so a photo
//! damaged in the library cannot silently replace a good copy.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sin_engine::Cancel;
use walkdir::WalkDir;

/// The backup's own folder, which is never copied into itself.
pub const OWN_FOLDER: &str = ".original-sin-backup";

/// The ending of a copy still being written and checked.
const PARTIAL: &str = "partial-backup";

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
    pub library: &'a Path,
    pub backup: &'a Path,
    /// When, as a folder name, for the earlier copies of changed files.
    pub stamp: &'a str,
    /// Also compare every copy already there, by hash, with the library.
    pub deep: bool,
}

/// Backs the library up, file by file, until done or stopped.
pub fn back_up(
    plan: Plan<'_>,
    cancel: &Cancel,
    report: &dyn Fn(usize, usize),
) -> Result<Summary, String> {
    check_places(plan.library, plan.backup)?;
    let files = library_files(plan.library);
    let mut summary = Summary::default();
    for (done, relative) in files.iter().enumerate() {
        if cancel.is_requested() {
            summary.stopped = true;
            break;
        }
        match back_up_one(plan, relative) {
            Ok(Done::Added) => summary.added += 1,
            Ok(Done::Replaced) => summary.replaced += 1,
            Ok(Done::Unchanged) => summary.unchanged += 1,
            Err(why) => summary.failed.push((relative.clone(), why)),
        }
        report(done + 1, files.len());
    }
    Ok(summary)
}

/// Refuses a backup folder that is missing, or that is inside the library
/// or holds it, which would copy the backup into itself.
pub fn check_places(library: &Path, backup: &Path) -> Result<(), String> {
    let library = library.canonicalize().map_err(|e| format!("The library cannot be read: {e}"))?;
    let backup =
        backup.canonicalize().map_err(|e| format!("The backup folder cannot be reached: {e}"))?;
    if backup.starts_with(&library) || library.starts_with(&backup) {
        return Err("The backup folder must be outside the library, and not hold it.".to_owned());
    }
    Ok(())
}

/// Every file in the library, as paths inside it, in a steady order.
fn library_files(library: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(library)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.path().strip_prefix(library).ok().map(Path::to_path_buf))
        .filter(|relative| !is_partial(relative))
        .collect();
    files.sort();
    files
}

fn is_partial(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == PARTIAL)
}

enum Done {
    Added,
    Replaced,
    Unchanged,
}

fn back_up_one(plan: Plan<'_>, relative: &Path) -> Result<Done, String> {
    let source = plan.library.join(relative);
    let target = plan.backup.join(relative);
    let read = |e: io::Error| e.to_string();
    let facts = fs::metadata(&source).map_err(read)?;
    let Ok(there) = fs::metadata(&target) else {
        copy_checked(&source, &target, &facts)?;
        return Ok(Done::Added);
    };
    if same_file(&facts, &there) && (!plan.deep || same_content(&source, &target)?) {
        return Ok(Done::Unchanged);
    }
    let aside = plan.backup.join(OWN_FOLDER).join("replaced").join(plan.stamp).join(relative);
    set_aside(&target, &aside)?;
    copy_checked(&source, &target, &facts).inspect_err(|_| drop(fs::rename(&aside, &target)))?;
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

fn same_content(a: &Path, b: &Path) -> Result<bool, String> {
    Ok(hash_file(a)? == hash_file(b)?)
}

/// Moves the backup's earlier copy out of the way, keeping it.
fn set_aside(target: &Path, aside: &Path) -> Result<(), String> {
    if let Some(folder) = aside.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fs::rename(target, aside).map_err(|e| format!("its earlier copy could not be kept: {e}"))
}

/// Copies under a temporary name, reads the copy back to compare it by
/// hash with what was read, gives it the original's time, then names it.
fn copy_checked(source: &Path, target: &Path, facts: &fs::Metadata) -> Result<(), String> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let partial = partial_name(target);
    let result = write_copy(source, &partial, facts.modified().ok())
        .and_then(|read| verify(&partial, read))
        .and_then(|()| fs::rename(&partial, target).map_err(|e| e.to_string()));
    if result.is_err() {
        drop(fs::remove_file(&partial));
    }
    result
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
        hasher.update(&buffer[..count]);
        output.write_all(&buffer[..count]).map_err(fail)?;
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
