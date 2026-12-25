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

    /// How often a file that two save at once is read torn meanwhile.
    fn torn(target: &Path, texts: &[Vec<u8>; 2]) -> usize {
        std::thread::scope(|scope| {
            for text in texts {
                scope.spawn(|| (0..200).for_each(|_| drop(replace(target, text))));
            }
            let torn = |_: &i32| fs::read(target).is_ok_and(|read| !texts.contains(&read));
            (0..2_000).filter(torn).count()
        })
    }

    #[test]
    fn a_file_that_two_windows_save_at_once_is_never_torn() {
        let folder = tempfile::tempdir().expect("temp");
        let target = folder.path().join("albums.json");
        let texts = [vec![b'a'; 30_000], vec![b'b'; 40_000]];
        assert_eq!(torn(&target, &texts), 0);
        assert!(texts.contains(&fs::read(&target).expect("read")));
        assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 1);
    }

    #[test]
    fn what_another_window_is_writing_is_left_to_it() {
        let folder = tempfile::tempdir().expect("temp");
        let theirs = folder.path().join(".a.xmp.partial");
        fs::write(&theirs, b"half").expect("theirs");
        for save in [replace, replace_cached] {
            save(&folder.path().join("a.xmp"), b"ours").expect("saved");
            assert_eq!(fs::read(folder.path().join("a.xmp")).expect("read"), b"ours");
            assert_eq!(fs::read(&theirs).expect("read"), b"half");
            assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 2);
        }
        fs::create_dir(folder.path().join("b.xmp")).expect("in the way");
        assert!(replace(&folder.path().join("b.xmp"), b"ours").is_err());
        assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 3, "and none of ours");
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
    fn why_a_file_cannot_be_saved_names_no_file_the_user_never_sees() {
        let folder = tempfile::tempdir().expect("temp");
        let error = replace(&folder.path().join("a".repeat(300)), b"text").expect_err("too long");
        assert!(!error.to_string().contains("partial"), "{error}");
    }

    #[test]
    fn a_folder_that_cannot_be_written_names_the_file() {
        let folder = tempfile::tempdir().expect("temp");
        let missing = folder.path().join("gone");
        let error = create_free(&missing, "a.jpg", b"x").expect_err("no folder");
        assert!(error.to_string().contains("a.jpg"), "{error}");
        assert_eq!(error.kind(), io::ErrorKind::NotFound, "and says why");
    }

    #[test]
    fn free_names_count_up_past_taken_ones() {
        let folder = tempfile::tempdir().expect("temp");
        let made = |name| create_free(folder.path(), name, b"x").expect("written");
        assert_eq!(made("a.jpg"), folder.path().join("a.jpg"));
        fs::create_dir(folder.path().join("a (2).jpg")).expect("a folder of that name");
        assert_eq!(made("a.jpg"), folder.path().join("a (3).jpg"));
        assert_eq!(made("README"), folder.path().join("README"));
        assert_eq!(made("README"), folder.path().join("README (2)"));
    }
}
