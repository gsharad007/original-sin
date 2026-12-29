//! Notes of what is said of photos: a line each, with the photo's full
//! path, which virtual copy it is, and what its sidecar would hold. The
//! last line of a photo counts.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sin_catalog::{Meta, xmp};
use sin_engine::{Unreadable, scan_file};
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
    parse(&fs::read(file).unwrap_or_default()).0
}

/// The notes these lines hold, and the lines that cannot be read.
fn parse(text: &[u8]) -> (Notes, Vec<&[u8]>) {
    let lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').collect();
    let lines = lines.into_par_iter().filter(|line| !line.trim_ascii().is_empty());
    let read: Vec<_> = lines.map(|line| note(line).ok_or(line)).collect();
    let damaged = read.iter().filter_map(|note| note.as_ref().err().copied()).collect();
    (read.into_iter().flatten().collect(), damaged)
}

fn note(line: &[u8]) -> Option<((PathBuf, u16), Meta)> {
    let (path, copy, said): (PathBuf, u16, String) = serde_json::from_slice(line).ok()?;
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
    add(file, lines.as_bytes())
}

/// Adds lines below those of the file, even if its last was cut short, and
/// sees them onto the disk.
fn add(file: &Path, lines: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().read(true).append(true).create(true).open(file)?;
    let start: &[u8] = if is_cut_short(&mut file) { b"\n" } else { b"" };
    file.write_all(&[start, lines].concat())?;
    file.sync_all()
}

fn is_cut_short(file: &mut File) -> bool {
    let mut last = *b"\n";
    let read = file.seek(SeekFrom::End(-1)).and_then(|_| file.read_exact(&mut last));
    read.is_ok() && last != *b"\n"
}

/// Keeps only these notes in a file.
fn keep(file: &Path, notes: &Notes) {
    let line = |((path, copy), meta): (&(PathBuf, u16), &Meta)| line(path, *copy, meta);
    let lines: BTreeSet<String> = notes.iter().map(line).collect();
    // WHY: what is left there is only written once more, and the same
    drop(replace(file, lines.into_iter().collect::<String>().as_bytes()));
}

/// Changes the notes in a file, if it is there, while no one else does.
/// Gives what the change does, and what of the file cannot be read: that
/// is kept, in a file beside it if it is only some of the lines.
pub(super) fn revise<T: Default>(
    file: &Path,
    change: impl FnOnce(&mut Notes) -> T,
) -> (T, Option<Unreadable>) {
    if file.exists() { revised(file, change) } else { Default::default() }
}

fn revised<T: Default>(
    file: &Path,
    change: impl FnOnce(&mut Notes) -> T,
) -> (T, Option<Unreadable>) {
    let _writing = writing(file);
    let read = whole(file).map(|(mut notes, damaged)| {
        let told = change(&mut notes);
        keep(file, &notes);
        (told, damaged)
    });
    read.unwrap_or_else(|why| (T::default(), Some(Unreadable::new(file, &why))))
}

/// The notes in a file, with the lines that cannot be read set aside.
fn whole(file: &Path) -> io::Result<(Notes, Option<Unreadable>)> {
    let text = fs::read(file)?;
    let (notes, damaged) = parse(&text);
    if damaged.is_empty() {
        return Ok((notes, None));
    }
    let beside = file.with_extension("damaged");
    add(&beside, &[damaged.join(&b'\n').as_slice(), b"\n"].concat())?;
    Ok((notes, Some(Unreadable::new(beside, &told(damaged.len())))))
}

fn told(damaged: usize) -> String {
    let notes = if damaged == 1 { "1 note".to_owned() } else { format!("{damaged} notes") };
    format!("{notes} of what was said of photos could not be read, and can be found here")
}
