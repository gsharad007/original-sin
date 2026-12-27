use std::path::PathBuf;
use std::sync::Arc;

use sin_core::{Choice, Gains, Layout};
use sin_engine::{Kept, Outcome, Parts, Progress, Scan, Thoroughness};

use super::bucket::Filter;
use super::command::Side;

/// How a scan ended.
#[derive(Debug)]
pub enum ScanEnd {
    /// It finished, with what it found.
    Done(Box<Scan>),
    /// The user stopped it.
    Cancelled,
    /// It failed, for this reason.
    Failed(String),
}

/// What a library's folder looks like before anything is copied into it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The library's folder.
    pub library: PathBuf,
    /// The layout its folders follow already, if any.
    pub layout: Option<Layout>,
    /// How many bytes its disk has free, if it says.
    pub free: Option<u64>,
}

/// Something that happened: a click, or work coming back.
#[derive(Debug)]
pub enum Msg {
    /// The user asked to choose a folder.
    Browse(Side),
    /// The user asked to choose a Takeout zip.
    BrowseZip,
    /// The user chose a folder or zip.
    Picked(Side, PathBuf),
    /// The user chose how copies are put into folders.
    ChooseLayout(Layout),
    /// The user chose how hard to look for copies.
    ChooseDepth(Thoroughness),
    /// The library was looked at.
    LibrarySeen(Seen),
    /// The user chose whether to bring all zips of an export, or one.
    BringWhole(bool),
    /// The user chose whether to read every file again.
    ReadAgain(bool),
    /// The zips of the export that this one is of were found.
    PartsCounted(PathBuf, Parts),
    /// The user asked to scan.
    StartScan,
    /// The work has got this far.
    Progress(Progress),
    /// The scan ended.
    ScanEnded(ScanEnd),
    /// The user asked to stop the work.
    CancelRequested,
    /// The user chose which files to list.
    Show(Filter),
    /// The user picked a Takeout file.
    Select(PathBuf),
    /// A file's preview was read, or could not be.
    PreviewReady(PathBuf, Option<Arc<[u8]>>),
    /// The user chose to import every file in doubt that is a better copy.
    ImportAllRicher,
    /// The user chose to keep the original of every file in doubt that is
    /// the same photo and no better.
    KeepAllSame,
    /// The user chose whether to reject the library's photos that are in
    /// Google's bin.
    RejectBinned(bool),
    /// How sharp the file picked is and the one it is compared with, once
    /// measured.
    Measured(PathBuf, [u16; 2]),
    /// The user chose for the picked file.
    Decide(Choice),
    /// The user chose for every file still in doubt.
    DecideAll(Choice),
    /// The user typed what the files listed should be of.
    Narrow(String),
    /// The user chose for every file listed that is new or in doubt.
    DecideListed(Choice),
    /// The user chose to leave out each edited version whose original comes
    /// too or is in the library.
    LeaveOutEdited,
    /// What the copies chosen would add was worked out.
    Weighed(Gains),
    /// The choices made when the same two were merged before.
    ChoicesFound(Kept),
    /// The user asked to copy.
    AskCommit,
    /// The user thought better of copying.
    DropCommit,
    /// The user confirmed the copying.
    Commit,
    /// The copying ended, with what became of each file.
    Absolved(Vec<Outcome>),
    /// The user asked to save the report.
    ExportReport,
    /// The user asked to open the library's folder.
    OpenLibrary,
    /// Shows the photos just brought in, in the app's own library.
    ShowNew,
    /// The user asked to start again.
    Restart,
}
