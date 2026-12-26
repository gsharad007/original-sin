use std::path::PathBuf;
use std::sync::Arc;

use sin_core::{Action, CopyJob, Layout};
use sin_engine::{Chosen, Outcome, Scan, Thoroughness, Unreadable};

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
    /// The Takeout's folder or zip.
    pub takeout: PathBuf,
    /// How copies are put into dated folders.
    pub layout: Layout,
    /// Whether the user chose the layout.
    pub by_hand: bool,
    /// How hard the scan looks for copies.
    pub depth: Thoroughness,
}

/// Work the shell does for the merge.
#[derive(Debug)]
#[must_use]
pub enum Cmd {
    /// Asks the user for a folder.
    PickFolder(Side),
    /// Asks the user for a Takeout zip.
    PickZip,
    /// Reads a Takeout file to preview.
    LoadPreview {
        /// What is merged.
        request: ScanRequest,
        /// The file, within the Takeout.
        path: PathBuf,
    },
    /// Looks at which folders the library has, and what its disk has free.
    LookAt(PathBuf),
    /// Counts the zips of the export that this one is of.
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
        /// What became of each copy; empty before copying.
        outcomes: Arc<Vec<Outcome>>,
        /// The files that could not be read, and why.
        unreadable: Vec<Unreadable>,
    },
    /// Opens a folder in the system's file manager.
    OpenFolder(PathBuf),
}
