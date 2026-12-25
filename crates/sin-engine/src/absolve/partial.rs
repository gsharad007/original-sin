//! A copy while it is being made, and how it gets its name.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sin_core::CopyJob;

/// The name of a copy still being made: the same each time, so that one
/// left behind by a crash is written over by the next try.
pub(super) fn partial_name(target: &Path) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.original-sin-partial"))
}

pub(super) fn write_stream(reader: &mut dyn Read, partial: &Path) -> io::Result<()> {
    let mut out = File::create(partial)?;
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

fn moved(partial: &Path, target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(target).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(partial, target)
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
            fs::write(&partial, b"other").expect("write");
            let taken = publish(&partial, &target).map_err(|why| why.kind());
            assert_eq!(taken, Err(io::ErrorKind::AlreadyExists));
            assert!(target.exists());
        }
    }
}
