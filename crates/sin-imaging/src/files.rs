//! The only ways this crate writes: replace a file it owns through a
//! temporary sibling, or create a new file that did not exist.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Replaces `target` with `bytes` through a temporary sibling, so a reader
/// never sees half a file.
///
/// # Errors
///
/// When the folder, the sibling or the rename cannot be written.
pub fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = target.with_file_name(format!(".{name}.partial"));
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&partial, bytes)?;
    fs::rename(&partial, target)
}

/// Writes `bytes` to `path`, which must not exist yet, and removes the file
/// again if writing fails part way.
///
/// # Errors
///
/// When `path` exists or cannot be written.
pub fn create_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(fs::remove_file(path));
    }
    written
}

/// Writes `bytes` to a new file named `file_name`, or `name (2).ext` and
/// so on, in `folder`. If another writer takes the name first, tries the
/// next one, so parallel writes of one name all land.
///
/// # Errors
///
/// When no free name can be written.
pub fn create_free(folder: &Path, file_name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
    for _ in 0..TRIES {
        let target = free_name(folder, file_name);
        match create_new(&target, bytes) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = error,
            Err(error) => return Err(with_path(&target, &error)),
        }
    }
    Err(with_path(&folder.join(file_name), &last))
}

/// How often a name taken in a race is tried again.
const TRIES: usize = 64;

fn with_path(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// `name.ext`, or `name (2).ext` and so on if that is taken.
fn free_name(folder: &Path, file_name: &str) -> PathBuf {
    let (stem, extension) = file_name.rsplit_once('.').unwrap_or((file_name, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    std::iter::once(folder.join(file_name))
        .chain((2..=u32::MAX).map(|n| folder.join(format!("{stem} ({n}){dot}{extension}"))))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| folder.join(file_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_leaves_no_partial_file_behind() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("deep/a.xmp");
        replace(&target, b"one").expect("first");
        replace(&target, b"two").expect("second");
        assert_eq!(fs::read(&target).expect("read"), b"two");
        assert_eq!(fs::read_dir(target.parent().expect("parent")).expect("list").count(), 1);
    }

    #[test]
    fn creating_never_overwrites() {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("a.jpg");
        create_new(&path, b"first").expect("create");
        assert!(create_new(&path, b"second").is_err());
        assert_eq!(fs::read(&path).expect("read"), b"first");
    }

    fn write_one(folder: &Path) -> PathBuf {
        create_free(folder, "a.jpg", b"x").expect("write")
    }

    #[test]
    fn many_writers_of_one_name_all_land() {
        let folder = tempfile::tempdir().expect("temp");
        let written = std::sync::Mutex::new(std::collections::BTreeSet::new());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| written.lock().expect("lock").insert(write_one(folder.path())));
            }
        });
        assert_eq!(written.into_inner().expect("lock").len(), 8);
    }

    #[test]
    fn a_folder_that_cannot_be_written_names_the_file() {
        let folder = tempfile::tempdir().expect("temp");
        let missing = folder.path().join("gone");
        let error = create_free(&missing, "a.jpg", b"x").expect_err("no folder");
        assert!(error.to_string().contains("a.jpg"), "{error}");
    }

    #[test]
    fn free_names_count_up_past_taken_ones() {
        let folder = tempfile::tempdir().expect("temp");
        assert_eq!(free_name(folder.path(), "a.jpg"), folder.path().join("a.jpg"));
        fs::write(folder.path().join("a.jpg"), b"x").expect("write");
        fs::write(folder.path().join("a (2).jpg"), b"x").expect("write");
        assert_eq!(free_name(folder.path(), "a.jpg"), folder.path().join("a (3).jpg"));
        fs::write(folder.path().join("README"), b"x").expect("write");
        assert_eq!(free_name(folder.path(), "README"), folder.path().join("README (2)"));
    }
}
