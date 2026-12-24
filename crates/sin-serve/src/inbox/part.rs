//! A file as it arrives, until it has a name of its own.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sin_core::ContentHash;
use sin_imaging::files::create_free;

use super::Sent;

/// A file that has not all arrived, or has no name of its own yet, which
/// is gone once it is dropped.
pub(super) struct Part {
    path: PathBuf,
    /// Whether it has a name of its own now, so that the one it had may be
    /// that of another.
    settled: bool,
}

impl Part {
    /// An empty one in the folder, under a name no other has now.
    pub(super) fn new(folder: &Path, name: &str) -> io::Result<Self> {
        let path = create_free(folder, name, b"")?;
        Ok(Self { path, settled: false })
    }

    /// Gives it a name in the folder that no other has.
    pub(super) fn settle(mut self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        let place = settle(&self.path, folder, name)?;
        self.settled = true;
        Ok(place)
    }

    /// Writes all of what was sent, and tells what it holds.
    pub(super) fn write(&self, sent: Sent<'_>) -> io::Result<ContentHash> {
        let Sent { length, changed, body, .. } = sent;
        let mut writing =
            Writing { file: File::create(&self.path)?, hasher: blake3::Hasher::new() };
        if io::copy(&mut body.take(length), &mut writing)? < length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let changed = changed.map(Duration::from_millis);
        writing.end(changed.and_then(|changed| UNIX_EPOCH.checked_add(changed)))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.settled {
            drop(fs::remove_file(&self.path));
        }
    }
}

/// A file being written, and what it holds so far.
struct Writing {
    file: File,
    hasher: blake3::Hasher,
}

impl Writing {
    /// Makes sure the file is kept, dated as the device had it.
    fn end(self, changed: Option<SystemTime>) -> io::Result<ContentHash> {
        // WHY: a date the disk does not take is no reason to refuse the photo
        let _dated = changed.map(|changed| self.file.set_modified(changed));
        self.file.sync_all()?;
        Ok(ContentHash::from_bytes(*self.hasher.finalize().as_bytes()))
    }
}

impl Write for Writing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.file.write(bytes)?;
        self.hasher.update(bytes.get(..count).unwrap_or_default());
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Moves a file into the folder under a name no other has.
pub(super) fn settle(from: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    // WHY: an empty file takes the name first, so that two at once cannot both have it
    let place = create_free(folder, name, b"")?;
    let moved = fs::rename(from, &place);
    if moved.is_err() {
        drop(fs::remove_file(&place));
    }
    moved.map(|()| place)
}
