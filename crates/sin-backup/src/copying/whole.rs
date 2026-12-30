//! A copy made whole: written under a name of its own, read back and
//! compared.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sin_engine::Unfinished;

const GONE: &str = "the backup disk is not there any more";
const NO_ROOM: &str = "the backup disk has no room for it";

/// Copies the file beside `target` under a name of its own, reads the copy
/// back to compare it by hash with what was read, and gives it the
/// original's time.
pub(super) fn copied(
    source: &Path,
    target: &Path,
    unfinished: &Unfinished,
) -> Result<PathBuf, String> {
    let facts = fs::metadata(source).map_err(|e| e.to_string())?;
    // WHY: that goes first, as it fails when the disk is gone, where no folder must be made in its place
    let partial = unfinished.name_for(target).map_err(|e| e.to_string())?;
    make_folder(target)?;
    fits(target, facts.len())?;
    let output = File::create_new(&partial).map_err(|e| e.to_string())?;
    let read = {
        let _turn = unfinished.turn();
        if unfinished.is_on_record() { write_copy(source, &output) } else { Err(GONE.to_owned()) }
    };
    let written = read.and_then(|read| on_disk(&output, facts.modified().ok()).map(|()| read));
    let checked = written.and_then(|read| verify(&partial, read));
    checked.inspect_err(|_| drop(fs::remove_file(&partial))).map(|()| partial)
}

pub(super) fn make_folder(target: &Path) -> Result<(), String> {
    target.parent().map_or(Ok(()), |folder| fs::create_dir_all(folder).map_err(|e| e.to_string()))
}

/// Fails when the disk says it has less free than so many bytes.
pub(super) fn fits(target: &Path, bytes: u64) -> Result<(), String> {
    let free = target.parent().and_then(sin_engine::free_space);
    if free.is_none_or(|free| free >= bytes) { Ok(()) } else { Err(NO_ROOM.to_owned()) }
}

/// Writes the copy, returning the hash of what was read from the source.
fn write_copy(source: &Path, mut output: &File) -> Result<blake3::Hash, String> {
    let mut input = File::open(source).map_err(|e| e.to_string())?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let count = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        let read = buffer.get(..count).unwrap_or_default();
        hasher.update(read);
        output.write_all(read).map_err(|e| e.to_string())?;
    }
    Ok(hasher.finalize())
}

/// Gives the copy the original's time, and waits until the disk has all of
/// it.
fn on_disk(output: &File, time: Option<SystemTime>) -> Result<(), String> {
    let dated = time.map_or(Ok(()), |time| output.set_modified(time));
    dated.and_then(|()| output.sync_all()).map_err(|e| e.to_string())
}

/// Reads the copy back and compares it with what was read from the source.
pub(super) fn verify(copy: &Path, read: blake3::Hash) -> Result<(), String> {
    if hash_file(copy)? == read {
        Ok(())
    } else {
        Err("the copy read back differently, so it was not kept".to_owned())
    }
}

pub(super) fn hash_file(path: &Path) -> Result<blake3::Hash, String> {
    let mut hasher = blake3::Hasher::new();
    let file = File::open(path).map_err(|e| e.to_string())?;
    hasher.update_reader(file).map_err(|e| e.to_string())?;
    Ok(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_larger_than_what_the_disk_has_free_is_not_begun() {
        let disk = tempfile::tempdir().expect("temp");
        let target = disk.path().join("a.jpg");
        assert_eq!(fits(&target, 1), Ok(()));
        assert_eq!(fits(&target, u64::MAX), Err(NO_ROOM.to_owned()));
        assert_eq!(fits(Path::new(""), u64::MAX), Ok(()), "unless nothing says");
    }

    #[test]
    fn a_copy_that_reads_back_differently_is_refused() {
        let folder = tempfile::tempdir().expect("temp");
        let copy = folder.path().join("a.jpg");
        fs::write(&copy, b"photo").expect("write");
        assert_eq!(verify(&copy, blake3::hash(b"photo")), Ok(()));
        assert!(
            verify(&copy, blake3::hash(b"other")).is_err_and(|why| why.contains("differently"))
        );
    }
}
