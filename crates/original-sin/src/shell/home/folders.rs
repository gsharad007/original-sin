//! The folders that what phones sent waits in until it is imported.

use std::io;
use std::path::PathBuf;

/// Where what was sent waits: what has just arrived in a folder of its own,
/// and in others what was put aside to be imported, each time into a new
/// one. What arrives later is so never among what an import is done with.
#[derive(Clone)]
pub(super) struct Folders(PathBuf);

impl Folders {
    pub(super) const fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    pub(super) fn arriving(&self) -> PathBuf {
        self.0.join("new")
    }

    /// What was put aside before, and not yet imported.
    fn aside(&self) -> impl Iterator<Item = PathBuf> {
        let folders = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        let (arriving, folders) = (self.arriving(), folders.map(|entry| entry.path()));
        folders.filter(move |path| path.is_dir() && *path != arriving)
    }

    pub(super) fn waiting(&self) -> usize {
        let folders = self.aside().chain([self.arriving()]);
        folders.map(|folder| sin_serve::waiting(&folder)).sum()
    }

    /// Puts all that waits aside in one new folder.
    pub(super) fn gather(&self) -> io::Result<PathBuf> {
        let before: Vec<_> = self.aside().collect();
        let fresh = self.fresh()?;
        for folder in before {
            sin_serve::take(&folder, &fresh)?;
            // WHY: this removes only an empty folder; one that still holds something stays
            drop(std::fs::remove_dir(folder));
        }
        sin_serve::take(&self.arriving(), &fresh)?;
        Ok(fresh)
    }

    fn fresh(&self) -> io::Result<PathBuf> {
        let free = (1..u32::MAX).map(|number| self.0.join(number.to_string()));
        let mut free = free.filter(|folder| !folder.exists());
        let folder = free.next().ok_or(io::ErrorKind::AlreadyExists)?;
        std::fs::create_dir_all(&folder).map(|()| folder)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn what_arrives_during_an_import_is_never_put_among_what_is_imported() {
        let home = tempfile::tempdir().expect("temp");
        let folders = Folders(home.path().join("sent"));
        let arrives = |name: &str| {
            std::fs::create_dir_all(folders.arriving()).expect("mkdir");
            std::fs::write(folders.arriving().join(name), name).expect("write");
        };
        let names = |folder: &Path| {
            let names = std::fs::read_dir(folder).expect("read").flatten();
            let names = names.map(|entry| entry.file_name().to_string_lossy().into_owned());
            names.collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>()
        };
        arrives("a.jpg");
        let first = folders.gather().expect("gathered");
        arrives("b.jpg");
        assert_eq!((names(&first), folders.waiting()), (vec!["a.jpg".to_owned()], 2));
        let second = folders.gather().expect("gathered");
        assert_ne!(first, second, "what clears the first cannot touch the second");
        assert_eq!(names(&second), ["a.jpg", "b.jpg"], "what was left is imported too");
        assert!(!first.exists() && folders.waiting() == 2);
    }
}
