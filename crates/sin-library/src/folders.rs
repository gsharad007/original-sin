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

use sin_imaging::files::replace;

const FOLDER: &str = ".original-sin";
const FILE: &str = "folders.txt";

fn file(root: &Path) -> PathBuf {
    root.join(FOLDER).join(FILE)
}

/// The folders added to the library, in the order they were added.
pub fn load(root: &Path) -> Vec<PathBuf> {
    let text = fs::read_to_string(file(root)).unwrap_or_default();
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.map(PathBuf::from).filter(|path| path.is_absolute()).collect()
}

fn save(root: &Path, folders: &[PathBuf]) -> io::Result<()> {
    let mut text = String::new();
    for folder in folders {
        text.push_str(&folder.to_string_lossy());
        text.push('\n');
    }
    replace(&file(root), text.as_bytes())
}

/// Adds a folder to the library, if it is a folder that holds none of
/// the library's folders and is held by none of them; gives back them all.
///
/// # Errors
///
/// Fails with the reason when the folder is refused.
pub fn add(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut folders = load(root);
    check(root, &folders, folder)?;
    folders.push(folder.to_path_buf());
    save(root, &folders).map_err(|error| format!("The folder could not be added ({error})."))?;
    Ok(folders)
}

/// Takes a folder out of the library, leaving its files where they are;
/// gives back the rest.
///
/// # Errors
///
/// Fails when the library's list of folders cannot be saved.
pub fn remove(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut folders = load(root);
    folders.retain(|kept| kept != folder);
    save(root, &folders).map_err(|error| format!("The folder could not be removed ({error})."))?;
    Ok(folders)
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
    fn a_library_that_cannot_be_written_says_so() {
        let (root, a) = (folder(), folder());
        fs::write(root.path().join(FOLDER), b"a file in the way").expect("blocked");
        let added = add(root.path(), a.path()).expect_err("blocked");
        assert!(added.contains("could not be added"), "{added}");
        let removed = remove(root.path(), a.path()).expect_err("blocked");
        assert!(removed.contains("could not be removed"), "{removed}");
    }
}
