//! Copying one file so that nothing is lost whatever fails: the copy is
//! made whole and compared under a name of its own first, what it takes the
//! place of is kept, and no file is ever written over.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use sin_engine::{Unfinished, publish};

mod whole;

use whole::{copied, hash_file, make_folder};

/// How far apart two file times may be and still count as the same: FAT
/// disks keep times to two seconds.
const SAME_TIME: Duration = Duration::from_secs(2);

const APPEARED: &str = "another file is there now, so that was left as it is";

/// What was done with one file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Done {
    Added,
    Replaced,
    Unchanged,
}

/// Makes `target` a checked copy of `source`, unless it is one already;
/// deep, by comparing them. What was there is kept at `aside`.
pub(crate) fn renew(
    files: (&Path, &Path),
    (deep, unfinished): (bool, &Unfinished),
    aside: impl FnOnce() -> PathBuf,
) -> Result<Done, String> {
    let (source, target) = files;
    let facts = fs::metadata(source).map_err(|e| e.to_string())?;
    let Ok(there) = fs::metadata(target) else { return add(files, unfinished) };
    if same_file(&facts, &there) && (!deep || is_same(files, unfinished)?) {
        return Ok(Done::Unchanged);
    }
    let partial = copied(source, target, unfinished)?;
    let placed = replace(&partial, (target, &aside()), unfinished);
    placed.map(|()| Done::Replaced).inspect_err(|_| drop(fs::remove_file(&partial)))
}

/// Makes `target` a checked copy of `source` where nothing is: a file that
/// is there by then stays.
pub(crate) fn add(
    (source, target): (&Path, &Path),
    unfinished: &Unfinished,
) -> Result<Done, String> {
    if fs::symlink_metadata(target).is_ok() {
        return Err(APPEARED.to_owned());
    }
    let partial = copied(source, target, unfinished)?;
    let placed = publish(&partial, target).inspect_err(|_| drop(fs::remove_file(&partial)));
    placed.map(|()| Done::Added).map_err(|why| not_placed(&why))
}

/// Why a finished copy did not get its name.
fn not_placed(why: &io::Error) -> String {
    let is_taken = why.kind() == io::ErrorKind::AlreadyExists;
    if is_taken { APPEARED.to_owned() } else { why.to_string() }
}

/// Puts the finished copy in the place of `target`, which goes to `aside`,
/// or comes back if that fails.
fn replace(
    partial: &Path,
    (target, aside): (&Path, &Path),
    unfinished: &Unfinished,
) -> Result<(), String> {
    set_aside((target, aside), unfinished)
        .map_err(|why| format!("its earlier copy could not be kept: {why}"))?;
    publish(partial, target).map_err(|why| put_back((aside, target), unfinished, &why))
}

/// Puts the earlier copy back after its replacement failed, and says why
/// that did; if this fails too, also where the earlier copy is.
fn put_back(
    (aside, target): (&Path, &Path),
    unfinished: &Unfinished,
    why: &dyn std::fmt::Display,
) -> String {
    match set_aside((aside, target), unfinished) {
        Ok(()) => why.to_string(),
        Err(also) => format!(
            "{why}; its earlier copy could not be put back either ({also}), and is at {}",
            aside.display()
        ),
    }
}

/// Where to keep the earlier copy of a file: in the folder for this time
/// in `replaced`, or one numbered after it while an earlier copy is there.
pub(crate) fn free_place(replaced: &Path, stamp: &str, relative: &Path) -> PathBuf {
    let numbered = (2..=u32::MAX).map(|n| format!("{stamp} ({n})"));
    let mut places = std::iter::once(stamp.to_owned())
        .chain(numbered)
        .map(|folder| replaced.join(folder).join(relative));
    places
        .find(|place| fs::symlink_metadata(place).is_err())
        .unwrap_or_else(|| replaced.join(stamp).join(relative))
}

/// Moves a file to where nothing is; copied when it cannot be moved, as
/// from one disk to another, and then gone from its place only once the
/// copy is checked.
fn set_aside((from, to): (&Path, &Path), unfinished: &Unfinished) -> Result<(), String> {
    make_folder(to)?;
    if publish(from, to).is_ok() {
        return Ok(());
    }
    add((from, to), unfinished)?;
    fs::remove_file(from).map_err(|e| e.to_string())
}

/// Whether the two have the same size and, near enough, the same time.
pub(crate) fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    let near = match (a.modified(), b.modified()) {
        (Ok(a), Ok(b)) => {
            a.duration_since(b).or_else(|_| b.duration_since(a)).is_ok_and(|gap| gap <= SAME_TIME)
        }
        _ => false,
    };
    a.len() == b.len() && near
}

fn is_same((source, target): (&Path, &Path), unfinished: &Unfinished) -> Result<bool, String> {
    let _turn = unfinished.turn();
    same_content(source, target)
}

/// Whether the backup's copy holds what the library's file does. A copy
/// that cannot be read, as on a disk going bad, does not. The two are read
/// at once, as they are on two disks.
pub(crate) fn same_content(source: &Path, copy: &Path) -> Result<bool, String> {
    thread::scope(|scope| {
        let theirs = scope.spawn(|| hash_file(copy));
        let ours = hash_file(source)?;
        Ok(theirs.join().is_ok_and(|theirs| theirs.is_ok_and(|theirs| theirs == ours)))
    })
}

#[cfg(test)]
mod tests;
