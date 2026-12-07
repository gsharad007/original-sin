use std::path::PathBuf;
use std::sync::Arc;

use sin_core::{Choice, Layout};
use sin_engine::{Outcome, Progress, Scan, Thoroughness};

use super::bucket::Filter;
use super::command::Side;

#[derive(Debug)]
pub enum ScanEnd {
    Done(Box<Scan>),
    Cancelled,
    Failed(String),
}

#[derive(Debug)]
pub enum Msg {
    Browse(Side),
    BrowseZip,
    Picked(Side, PathBuf),
    ChooseLayout(Layout),
    ChooseDepth(Thoroughness),
    StartScan,
    Progress(Progress),
    ScanEnded(ScanEnd),
    CancelRequested,
    Show(Filter),
    Select(PathBuf),
    PreviewReady(PathBuf, Option<Arc<[u8]>>),
    ImportAllRicher,
    Decide(Choice),
    DecideAll(Choice),
    AskCommit,
    DropCommit,
    Commit,
    Absolved(Vec<Outcome>),
    ExportReport,
    OpenLibrary,
    Restart,
}
