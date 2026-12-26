//! A copy while it is being made, and how it gets its name.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sin_core::CopyJob;

const PARTIAL: &str = "original-sin-partial";
/// How old a copy still being made must be to be one that a crash left.
const LEFT_BEHIND: Duration = Duration::from_hours(24);

/// The name of a copy still being made: this program's own, as another may
/// be copying the same file there.
pub(super) fn partial_name(target: &Path) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.{}.{PARTIAL}", std::process::id()))
}

/// Clears a folder of the copies that a crash left half made long ago.
pub(super) fn clear_left_behind(folder: &Path) {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    for entry in entries.filter(|entry| is_left_behind(&entry.path())) {
        // WHY: one that cannot be cleared now is hidden, and cleared another time
        let _cleared = fs::remove_file(entry.path());
    }
}

fn is_left_behind(path: &Path) -> bool {
    let is_partial = path.extension().is_some_and(|extension| extension == PARTIAL);
    let made = || fs::symlink_metadata(path).and_then(|found| found.modified()).ok();
    is_partial
        && made()
            .and_then(|at| at.elapsed().ok())
            .and_then(|age| age.checked_sub(LEFT_BEHIND))
            .is_some()
}

/// Writes a new file, never into one that is there.
pub(super) fn write_stream(reader: &mut dyn Read, partial: &Path) -> io::Result<()> {
    let mut out = File::create_new(partial)?;
    io::copy(reader, &mut out).and_then(|_| out.sync_all())
}

/// Gives the copy its name, never in the place of another file: by a second
/// name for the same bytes, or where the disk has no such thing by moving it.
pub(super) fn publish(partial: &Path, target: &Path) -> io::Result<()> {
    let linked = fs::hard_link(partial, target);
    match linked.as_ref().map_err(io::Error::kind) {
        Ok(()) | Err(io::ErrorKind::AlreadyExists) => linked,
        Err(_) => moved(partial, target),
    }
}

/// Takes the name with an empty file first, which fails when any is there,
/// then puts the copy in the place of that.
fn moved(partial: &Path, target: &Path) -> io::Result<()> {
    drop(File::create_new(target)?);
    fs::rename(partial, target).inspect_err(|_| drop(fs::remove_file(target)))
}

pub(super) fn restore_time(target: &Path, job: &CopyJob) -> io::Result<()> {
    job.stamp.map_or(Ok(()), |stamp| crate::clock::set_modified(target, stamp.unix()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_never_takes_the_place_of_a_file() {
        for publish in [publish, moved] {
            let folder = tempfile::tempdir().expect("temp");
            let (partial, target) = (folder.path().join("p"), folder.path().join("a.jpg"));
            fs::write(&partial, b"new").expect("write");
            publish(&partial, &target).expect("a free name");
            drop(fs::remove_file(&partial));
            fs::write(&partial, b"other").expect("write");
            let taken = publish(&partial, &target).map_err(|why| why.kind());
            assert_eq!(taken, Err(io::ErrorKind::AlreadyExists));
            assert_eq!(fs::read(&target).expect("read"), b"new");
        }
    }

    #[test]
    fn a_copy_that_cannot_be_moved_leaves_nothing_at_its_name() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("a.jpg");
        assert!(moved(&folder.path().join("none"), &target).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn a_copy_is_never_written_into_a_file_that_is_there() {
        let folder = tempfile::tempdir().expect("temp");
        let partial = folder.path().join("p");
        fs::write(&partial, b"another's").expect("write");
        assert!(write_stream(&mut &b"mine"[..], &partial).is_err());
        assert_eq!(fs::read(&partial).expect("read"), b"another's");
    }

    #[test]
    fn only_half_made_copies_left_long_ago_are_cleared() {
        let folder = tempfile::tempdir().expect("temp");
        let names = [".old.jpg.7.original-sin-partial", ".new.jpg.7.original-sin-partial", "a.jpg"];
        let [old, new, photo] = names.map(|name| folder.path().join(name));
        for file in [&old, &new, &photo] {
            fs::write(file, b"x").expect("write");
        }
        for file in [&old, &photo] {
            crate::clock::set_modified(file, 1_000_000_000).expect("dated");
        }
        clear_left_behind(folder.path());
        assert_eq!((old.exists(), new.exists(), photo.exists()), (false, true, true));
    }
}
