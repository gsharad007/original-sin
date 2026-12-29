//! The only ways this crate writes: replace a file it owns through a
//! temporary sibling, or create a new file that did not exist.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What a new file holds, and what is done before it is taken as written.
type Written<'a> = (&'a [u8], fn(&File) -> io::Result<()>);

/// Replaces `target` with `bytes` through a temporary sibling, which is on
/// the disk before it takes the name: neither a reader nor a power cut
/// finds half a file, and two that write at once do not meet.
///
/// # Errors
///
/// When the folder, the sibling or the rename cannot be written.
pub fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    swap(target, (bytes, File::sync_all))
}

/// Replaces a file that can be made again, such as a thumbnail, without
/// waiting until it is on the disk.
///
/// # Errors
///
/// When the folder, the sibling or the rename cannot be written.
pub fn replace_cached(target: &Path, bytes: &[u8]) -> io::Result<()> {
    swap(target, (bytes, |_| Ok(())))
}

fn swap(target: &Path, written: Written<'_>) -> io::Result<()> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let folder = target.parent().unwrap_or_else(|| Path::new(""));
    fs::create_dir_all(folder)?;
    let partial = free(folder, &format!(".{name}.partial"), written)?;
    fs::rename(&partial, target).inspect_err(|_| drop(fs::remove_file(&partial)))
}

/// Writes `bytes` to `path`, which must not exist yet, and removes the file
/// again if writing fails part way.
///
/// # Errors
///
/// When `path` exists or cannot be written.
pub fn create_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    create(path, (bytes, File::sync_all))
}

fn create(path: &Path, (bytes, finish): Written<'_>) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| finish(&file));
    written.inspect_err(|_| drop(fs::remove_file(path)))
}

/// Writes `bytes` to a new file named `file_name`, or `name (2).ext` and
/// so on, in `folder`. If another writer takes the name first, tries the
/// next one, so parallel writes of one name all land.
///
/// # Errors
///
/// When no free name can be written.
pub fn create_free(folder: &Path, file_name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let made = free(folder, file_name, (bytes, File::sync_all));
    made.map_err(|error| with_path(&folder.join(file_name), &error))
}

fn free(folder: &Path, file_name: &str, written: Written<'_>) -> io::Result<PathBuf> {
    // WHY: Windows says no access, not that it is taken, where a folder has the name
    let untaken = names(folder, file_name).filter(|path| !path.exists());
    let made = untaken.map(|path| create(&path, written).map(|()| path));
    let mut made = made.filter_map(|made| match made {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
        made => Some(made),
    });
    made.next().unwrap_or_else(|| Err(io::ErrorKind::AlreadyExists.into()))
}

/// The most files of one name in a folder.
const MOST: u32 = 100_000;

fn with_path(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// `name.ext`, then `name (2).ext` and so on.
fn names(folder: &Path, file_name: &str) -> impl Iterator<Item = PathBuf> {
    let (stem, extension) = file_name.rsplit_once('.').unwrap_or((file_name, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    let more = (2..=MOST).map(move |n| folder.join(format!("{stem} ({n}){dot}{extension}")));
    std::iter::once(folder.join(file_name)).chain(more)
}

#[cfg(test)]
mod tests;
