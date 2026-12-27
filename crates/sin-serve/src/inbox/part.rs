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
    file: File,
    /// When the device last changed it.
    changed: Option<SystemTime>,
    /// Whether it has a name of its own now, so that the one it had may be
    /// that of another.
    settled: bool,
}

impl Part {
    /// An empty one in the folder, under a name no other has now.
    pub(super) fn new(folder: &Path, name: &str) -> io::Result<Self> {
        let path = create_free(folder, name, b"")?;
        let file = File::create(&path)?;
        Ok(Self { path, file, changed: None, settled: false })
    }

    /// Gives it a name in the folder that no other has, then the date the
    /// device had it under: with an old one before, it would look given up.
    pub(super) fn settle(mut self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        let place = settle(&self.path, folder, name)?;
        self.settled = true;
        // WHY: a date the disk does not take is no reason to refuse the photo
        let _dated = self.changed.map(|changed| self.file.set_modified(changed));
        self.file.sync_all()?;
        Ok(place)
    }

    /// Writes all of what was sent, and tells what it holds.
    pub(super) fn write(&mut self, sent: Sent<'_>) -> io::Result<ContentHash> {
        let Sent { length, changed, body, .. } = sent;
        self.changed = changed.and_then(moment);
        let mut writing = Writing { file: &self.file, hasher: blake3::Hasher::new() };
        if io::copy(&mut body.take(length), &mut writing)? < length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let content = ContentHash::from_bytes(*writing.hasher.finalize().as_bytes());
        self.file.sync_all().map(|()| content)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.settled {
            drop(fs::remove_file(&self.path));
        }
    }
}

/// What a file holds.
pub(super) fn held_by(path: &Path) -> io::Result<ContentHash> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(File::open(path)?)?;
    Ok(ContentHash::from_bytes(*hasher.finalize().as_bytes()))
}

/// The moment this many milliseconds after 1970, if there is one.
fn moment(milliseconds: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_millis(milliseconds))
}

/// A file being written, and what it holds so far.
struct Writing<'a> {
    file: &'a File,
    hasher: blake3::Hasher,
}

impl Write for Writing<'_> {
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
