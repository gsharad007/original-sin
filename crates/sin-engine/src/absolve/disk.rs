//! What a copy does to the disk.

use std::fs::{self, File};
use std::io::{self, BufWriter, IntoInnerError, Read};
use std::path::Path;

use sin_core::CopyJob;

use crate::probe::CHUNK_BYTES;

/// Makes the folder a copy goes in, and fails when something has its name.
pub(super) fn make_way(target: &Path) -> io::Result<()> {
    target.parent().map_or(Ok(()), fs::create_dir_all)?;
    let is_taken = fs::symlink_metadata(target).is_ok();
    if is_taken { Err(io::ErrorKind::AlreadyExists.into()) } else { Ok(()) }
}

/// Writes a new file, never into one that is there.
pub(super) fn write_stream(reader: &mut dyn Read, partial: &Path) -> io::Result<File> {
    let mut out = BufWriter::with_capacity(CHUNK_BYTES, File::create_new(partial)?);
    io::copy(reader, &mut out)?;
    out.into_inner().map_err(IntoInnerError::into_error)
}

/// Gives the copy the time the Takeout says.
pub(super) fn restore_time(target: &Path, job: &CopyJob) -> io::Result<()> {
    job.stamp.map_or(Ok(()), |stamp| crate::clock::set_modified(target, stamp.unix()))
}
