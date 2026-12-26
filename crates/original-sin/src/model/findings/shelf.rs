//! Finding a scanned file by its path at once, among a hundred thousand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sin_core::{Edited, Facts};
use sin_engine::Scan;

use super::listed::Words;

/// The places of some files, in the order of their paths.
#[derive(Debug)]
pub(super) struct Shelf(Vec<usize>);

/// The files of both sides of a scan.
#[derive(Debug)]
pub(super) struct Shelves {
    pub library: Shelf,
    pub takeout: Shelf,
    /// What the files of the Takeout can be found by.
    pub words: Words,
    pub edited: Edited,
    /// The edited versions left out only because their original comes.
    pub for_original: BTreeSet<PathBuf>,
}

impl Shelves {
    pub(super) fn of(scan: &Scan) -> Self {
        Self {
            library: Shelf::of(&scan.library),
            takeout: Shelf::of(&scan.takeout),
            words: Words::of(scan),
            edited: Edited::of(&scan.takeout),
            for_original: BTreeSet::new(),
        }
    }
}

impl Shelf {
    fn of(files: &[Facts]) -> Self {
        let mut places: Vec<usize> = (0..files.len()).collect();
        places.sort_by_key(|&at| files.get(at).map(|facts| facts.path().as_os_str()));
        Self(places)
    }

    /// The file at `path` among the `files` this was made of.
    pub(super) fn find<'a>(&self, files: &'a [Facts], path: &Path) -> Option<&'a Facts> {
        files.get(self.place(files, path)?)
    }

    /// Where the file at `path` is among the `files` this was made of.
    pub(super) fn place(&self, files: &[Facts], path: &Path) -> Option<usize> {
        let path = Some(path.as_os_str());
        let named = |at: &usize| files.get(*at).map(|facts| facts.path().as_os_str());
        let place = self.0.binary_search_by_key(&path, named).ok()?;
        self.0.get(place).copied()
    }
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, MediaKind};

    use super::*;

    #[test]
    fn a_file_is_found_by_its_path_alone() {
        let named = |name: &str| {
            Facts::bare(name.into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]))
        };
        let files = ["b/2.jpg", "a.jpg", "b.jpg", "b/10.jpg"].map(named);
        let shelf = Shelf::of(&files);
        for facts in &files {
            let found = shelf.find(&files, facts.path());
            assert_eq!(found.map(Facts::path), Some(facts.path()));
        }
        assert!(shelf.find(&files, Path::new("b/3.jpg")).is_none());
        assert!(Shelf::of(&[]).find(&[], Path::new("a.jpg")).is_none());
    }
}
