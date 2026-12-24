//! Notes of what is said of photos: a line each, with the photo's full
//! path, which virtual copy it is, and what its sidecar would hold. The
//! last line of a photo counts.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Meta, xmp};
use sin_engine::scan_file;
use sin_imaging::files::replace;

/// What was said of each photo, and each virtual copy, by its full path.
pub(super) type Notes = HashMap<(PathBuf, u16), Meta>;

/// Held while notes are written, so none written meanwhile is lost, by
/// another window of the app either.
pub(super) fn writing(file: &Path) -> Option<File> {
    let lock = File::create(file.with_extension("lock")).ok()?;
    lock.lock().ok()?;
    Some(lock)
}

/// Beside the library's albums, what waits to be written.
pub(super) fn waiting(root: &Path) -> PathBuf {
    root.join(".original-sin").join("waiting.jsonl")
}

/// Beside it, what waits for photos that are gone to turn up.
pub(super) fn strays(root: &Path) -> PathBuf {
    waiting(root).with_file_name("strays.jsonl")
}

/// Where the notes of an added folder are kept, beside its scan.
pub(super) fn of_folder(folder: &Path, scans: &Path) -> PathBuf {
    scan_file(folder, scans).with_extension("notes")
}

/// Everything noted of the photos in these folders.
pub(super) fn of_folders(folders: &[PathBuf], scans: Option<&Path>) -> Notes {
    let Some(scans) = scans else { return Notes::new() };
    folders.iter().flat_map(|folder| read(&of_folder(folder, scans))).collect()
}

pub(super) fn text_of(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_default()
}

/// The notes in a file; a line that cannot be read is left out.
pub(super) fn read(file: &Path) -> Notes {
    let text = text_of(file);
    let lines: Vec<&str> = text.lines().collect();
    let read: Vec<_> = lines.into_par_iter().filter_map(note).collect();
    read.into_iter().collect()
}

fn note(line: &str) -> Option<((PathBuf, u16), Meta)> {
    let (path, copy, said): (PathBuf, u16, String) = serde_json::from_str(line).ok()?;
    Some(((path, copy), xmp::read(&said)))
}

pub(super) fn line(path: &Path, copy: u16, meta: &Meta) -> String {
    let said = xmp::write(None, meta);
    serde_json::to_string(&(path.to_string_lossy(), copy, said)).unwrap_or_default() + "\n"
}

/// Adds lines to the end of a file, if there are any.
pub(super) fn append(file: &Path, lines: &str) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    let _writing = writing(file);
    fs::OpenOptions::new().append(true).create(true).open(file)?.write_all(lines.as_bytes())
}

/// Keeps only these notes in a file.
pub(super) fn keep(file: &Path, notes: &Notes) {
    let line = |((path, copy), meta): (&(PathBuf, u16), &Meta)| line(path, *copy, meta);
    let lines: BTreeSet<String> = notes.iter().map(line).collect();
    // WHY: what is left there is only written once more, and the same
    drop(replace(file, lines.into_iter().collect::<String>().as_bytes()));
}

/// Changes the notes in a file, if it is there, while no one else does.
pub(super) fn revise<T: Default>(file: &Path, change: impl FnOnce(&mut Notes) -> T) -> T {
    if !file.exists() {
        return T::default();
    }
    let _writing = writing(file);
    let mut notes = read(file);
    let told = change(&mut notes);
    keep(file, &notes);
    told
}
