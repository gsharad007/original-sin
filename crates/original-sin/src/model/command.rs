use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::{Action, CopyJob, Layout, Roots};
use sin_engine::{Chosen, Outcome, Parts, Scan, Thoroughness};

/// One of the merge's two folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The library copied into.
    Library,
    /// The Takeout copied from.
    Takeout,
}

/// What to merge, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanRequest {
    /// The library's folder.
    pub library: PathBuf,
    /// The Takeout's folder or zip, as chosen.
    pub takeout: PathBuf,
    /// The zips of the export that the zip chosen is of.
    pub parts: Parts,
    /// Whether to merge all of them, not only the one chosen.
    pub whole: bool,
    /// How copies are put into dated folders.
    pub layout: Layout,
    /// Whether the user chose the layout.
    pub by_hand: bool,
    /// How hard the scan looks for copies.
    pub depth: Thoroughness,
    /// Whether to read every file again, changed or not.
    pub again: bool,
}

impl ScanRequest {
    /// A request to merge all of a Takeout, looking quickly for copies.
    #[must_use]
    pub fn new(library: PathBuf, takeout: PathBuf) -> Self {
        Self {
            library,
            takeout,
            parts: Parts::default(),
            whole: true,
            layout: Layout::YearDay,
            by_hand: false,
            depth: Thoroughness::Quick,
            again: false,
        }
    }

    /// The folder of all the export's zips, if they are merged together. One
    /// that holds the library, or is in it, cannot be: then the zip chosen
    /// is merged alone.
    fn together(&self) -> Option<&Path> {
        let folder = self.takeout.parent().filter(|_| self.whole && self.parts.zips.len() > 1)?;
        Roots::try_new(self.library.clone(), folder.to_path_buf()).is_ok().then_some(folder)
    }

    /// The folder or zip that is read.
    #[must_use]
    pub fn source(&self) -> &Path {
        self.together().unwrap_or(&self.takeout)
    }

    /// The only files read of the folder; none if all of it is.
    #[must_use]
    pub fn only(&self) -> &[PathBuf] {
        if self.together().is_some() { &self.parts.zips } else { &[] }
    }
}

/// A photo that a file in doubt is compared with, within its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    /// One in the library.
    Library(PathBuf),
    /// One in the Takeout.
    Takeout(PathBuf),
}

/// Work the shell does for the merge.
#[derive(Debug)]
#[must_use]
pub enum Cmd {
    /// Asks the user for a folder.
    PickFolder(Side),
    /// Asks the user for a Takeout zip.
    PickZip,
    /// Reads a file to preview.
    LoadPreview {
        /// What is merged.
        request: ScanRequest,
        /// The file: its path within the Takeout, or the whole path of one
        /// in the library.
        path: PathBuf,
    },
    /// Measures how sharp two photos are.
    Measure {
        /// What is merged.
        request: ScanRequest,
        /// The file in doubt, within the Takeout.
        path: PathBuf,
        /// What it is compared with.
        other: Beside,
    },
    /// Looks at which folders the library has, and what its disk has free.
    LookAt(PathBuf),
    /// Finds the zips of the export that this one is of.
    CountParts(PathBuf),
    /// Keeps the choices made, for when the same two are merged again.
    KeepChoices {
        /// What is merged.
        request: ScanRequest,
        /// Each choice, with what the file it is for holds.
        choices: Vec<Chosen>,
    },
    /// Works out what the copies would add to photos besides themselves.
    Weigh(Arc<Scan>, Arc<Vec<Action>>),
    /// Scans both folders.
    Scan(ScanRequest),
    /// Copies these files into the library.
    Absolve {
        /// What is merged.
        request: ScanRequest,
        /// The copies to make.
        jobs: Vec<CopyJob>,
    },
    /// Stops the scan or copying.
    Cancel,
    /// Asks where to save the report of the plan, and of the copying if it
    /// ran, then saves it.
    SaveReport {
        /// What was planned for each Takeout file.
        actions: Vec<Action>,
        /// What became of each copy; none if copying was never started.
        outcomes: Option<Arc<Vec<Outcome>>>,
        /// What the scan found.
        scan: Arc<Scan>,
    },
    /// Opens a folder in the system's file manager.
    OpenFolder(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_parts(library: &str, zips: &[&str]) -> ScanRequest {
        let parts = Parts { zips: zips.iter().map(PathBuf::from).collect(), missing: Vec::new() };
        ScanRequest { parts, ..ScanRequest::new(library.into(), "/in/t-001.zip".into()) }
    }

    #[test]
    fn the_zips_of_one_export_are_read_together_unless_told_not_to() {
        let all = of_parts("/library", &["t-001.zip", "t-002.zip"]);
        assert_eq!((all.source(), all.only().len()), (Path::new("/in"), 2));
        let one = ScanRequest { whole: false, ..all };
        assert_eq!((one.source(), one.only().len()), (Path::new("/in/t-001.zip"), 0));
        let alone = of_parts("/library", &["t-001.zip"]);
        assert_eq!((alone.source(), alone.only().len()), (Path::new("/in/t-001.zip"), 0));
    }

    #[test]
    fn zips_beside_the_library_are_read_one_at_a_time() {
        let beside = of_parts("/in/library", &["t-001.zip", "t-002.zip"]);
        assert_eq!((beside.source(), beside.only().len()), (Path::new("/in/t-001.zip"), 0));
    }
}
