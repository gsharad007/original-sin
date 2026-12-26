//! The folders a library is made of: its own, which holds its albums, and
//! any others added from elsewhere on the computer, such as a second disk.
//!
//! The others are kept, one full path a line, beside the albums, so the
//! library carries them wherever it is backed up. Photos in them are known
//! by their full path; photos in the library's own folder by their path
//! inside it.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use sin_engine::Unreadable;
use sin_imaging::files::replace;

const FOLDER: &str = ".original-sin";
const FILE: &str = "folders.txt";

fn file(root: &Path) -> PathBuf {
    root.join(FOLDER).join(FILE)
}

/// The lines of the list, those that name no folder on this computer too.
fn lines(root: &Path) -> io::Result<Vec<String>> {
    match fs::read(file(root)) {
        Ok(text) => Ok(String::from_utf8_lossy(&text).lines().map(str::to_owned).collect()),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(why) => Err(why),
    }
}

fn named(line: &str) -> Option<PathBuf> {
    Some(PathBuf::from(line.trim())).filter(|path| path.is_absolute())
}

/// The folders added to the library, in the order they were added.
#[must_use]
pub fn load(root: &Path) -> Vec<PathBuf> {
    lines(root).unwrap_or_default().iter().filter_map(|line| named(line)).collect()
}

/// The list of folders, if it is there but cannot be read, and why.
pub(crate) fn unread(root: &Path) -> Option<Unreadable> {
    lines(root).err().map(|why| Unreadable::new(file(root), &why))
}

/// Changes the list, whose other lines stay as they are; gives back the
/// folders now in it.
fn change(root: &Path, change: impl FnOnce(&mut Vec<String>)) -> io::Result<Vec<PathBuf>> {
    let mut lines = lines(root)?;
    change(&mut lines);
    let text: String = lines.iter().flat_map(|line| [line.as_str(), "\n"]).collect();
    replace(&file(root), text.as_bytes())?;
    Ok(lines.iter().filter_map(|line| named(line)).collect())
}

/// Adds a folder to the library, if it is a folder that holds none of
/// the library's folders and is held by none of them; gives back them all.
///
/// # Errors
///
/// Fails with the reason when the folder is refused.
pub fn add(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    check(root, &load(root), folder)?;
    change(root, |lines| lines.push(folder.to_string_lossy().into_owned()))
        .map_err(|error| format!("The folder could not be added ({error})."))
}

/// Takes a folder out of the library, leaving its files where they are;
/// gives back the rest.
///
/// # Errors
///
/// Fails when the library's list of folders cannot be saved.
pub fn remove(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    change(root, |lines| lines.retain(|line| named(line).as_deref() != Some(folder)))
        .map_err(|error| format!("The folder could not be removed ({error})."))
}

fn check(root: &Path, folders: &[PathBuf], folder: &Path) -> Result<(), String> {
    let shown = folder.display();
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(format!("{shown} is not a folder."));
    }
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let new = real(folder);
    let overlaps = |other: &Path| {
        let other = real(other);
        new.starts_with(&other) || other.starts_with(&new)
    };
    if overlaps(root) {
        return Err(format!("{shown} is the library's own folder, inside it or around it."));
    }
    let taken = folders.iter().find(|other| overlaps(other));
    taken.map_or(Ok(()), |other| {
        Err(format!("{shown} overlaps {}, already in the library.", other.display()))
    })
}

/// Whether a photo's path is inside one of the added folders: a full path
/// under one of them that never steps back up.
#[must_use]
pub fn within(folders: &[PathBuf], path: &Path) -> bool {
    let plain = !path.components().any(|part| matches!(part, Component::ParentDir));
    plain && folders.iter().any(|folder| path.starts_with(folder) && path != folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp")
    }

    #[test]
    fn folders_are_added_kept_and_removed() {
        let (root, a, b) = (folder(), folder(), folder());
        assert_eq!(load(root.path()), Vec::<PathBuf>::new());
        assert_eq!(add(root.path(), a.path()), Ok(vec![a.path().to_path_buf()]));
        let both = add(root.path(), b.path()).expect("b");
        assert_eq!(load(root.path()), both);
        assert_eq!(remove(root.path(), a.path()), Ok(vec![b.path().to_path_buf()]));
        assert_eq!(load(root.path()), [b.path()]);
        assert!(a.path().is_dir(), "its files are left where they are");
    }

    #[test]
    fn overlapping_missing_and_relative_folders_are_refused() {
        let (root, a) = (folder(), folder());
        let inside = root.path().join("inside");
        fs::create_dir(&inside).expect("inside");
        let refused = |folder: &Path| add(root.path(), folder).expect_err("refused");
        assert!(refused(root.path()).contains("library's own folder"));
        assert!(refused(&inside).contains("library's own folder"));
        assert!(refused(root.path().parent().expect("up")).contains("around it"));
        assert!(refused(&a.path().join("missing")).contains("is not a folder"));
        assert!(refused(Path::new("relative")).contains("is not a folder"));
        drop(add(root.path(), a.path()).expect("a"));
        let under = a.path().join("under");
        fs::create_dir(&under).expect("under");
        assert!(refused(&under).contains("overlaps"));
        assert!(refused(a.path()).contains("overlaps"));
    }

    #[test]
    fn only_full_paths_under_an_added_folder_are_within() {
        let a = folder();
        let folders = [a.path().to_path_buf()];
        assert!(within(&folders, &a.path().join("2024/b.jpg")));
        assert!(!within(&folders, a.path()), "the folder itself");
        assert!(!within(&folders, &a.path().join("../escape.jpg")));
        assert!(!within(&folders, Path::new("relative.jpg")));
        assert!(!within(&[], &a.path().join("b.jpg")));
    }

    #[test]
    fn broken_lines_and_relative_paths_in_the_file_are_skipped() {
        let (root, a) = (folder(), folder());
        let text = format!("\n  {}  \nrelative\n", a.path().display());
        replace(&file(root.path()), text.as_bytes()).expect("written");
        assert_eq!(load(root.path()), [a.path()]);
    }

    #[test]
    fn lines_that_name_no_folder_here_stay_when_others_come_and_go() {
        let (root, a, b) = (folder(), folder(), folder());
        let text = format!("on another computer\n{}\n", a.path().display());
        let damaged = [text.as_bytes(), b"caf\xe9\n"].concat();
        fs::create_dir(root.path().join(FOLDER)).expect("folder");
        fs::write(file(root.path()), damaged).expect("damaged");
        assert_eq!(load(root.path()), [a.path()]);
        assert_eq!(add(root.path(), b.path()).expect("b"), [a.path(), b.path()]);
        assert_eq!(remove(root.path(), a.path()).expect("a"), [b.path()]);
        let kept = fs::read_to_string(file(root.path())).expect("read");
        let still = format!("on another computer\ncaf\u{fffd}\n{}\n", b.path().display());
        assert_eq!(kept, still);
    }

    #[test]
    fn a_list_that_cannot_be_read_is_told_of_and_left_as_it_is() {
        let (root, a) = (folder(), folder());
        fs::create_dir_all(file(root.path())).expect("in the way");
        assert_eq!(unread(root.path()).map(|told| told.path), Some(file(root.path())));
        assert!(add(root.path(), a.path()).is_err() && remove(root.path(), a.path()).is_err());
        assert!(file(root.path()).is_dir() && load(root.path()).is_empty());
    }

    #[test]
    fn a_library_that_cannot_be_written_says_so() {
        let (root, a) = (folder(), folder());
        fs::write(root.path().join(FOLDER), b"a file in the way").expect("blocked");
        let added = add(root.path(), a.path()).expect_err("blocked");
        assert!(added.contains("could not be added"), "{added}");
        let removed = remove(root.path(), a.path()).expect_err("blocked");
        assert!(removed.contains("could not be removed"), "{removed}");
    }
}
