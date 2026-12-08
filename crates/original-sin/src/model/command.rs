use std::path::PathBuf;
use std::sync::Arc;

use sin_core::{Action, CopyJob, Layout};
use sin_engine::{Outcome, Thoroughness};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Library,
    Takeout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanRequest {
    pub library: PathBuf,
    pub takeout: PathBuf,
    pub layout: Layout,
    pub depth: Thoroughness,
}

#[derive(Debug)]
#[must_use]
pub enum Cmd {
    PickFolder(Side),
    PickZip,
    LoadPreview { request: ScanRequest, path: PathBuf },
    Scan(ScanRequest),
    Absolve { request: ScanRequest, jobs: Vec<CopyJob> },
    Cancel,
    SaveReport { actions: Vec<Action>, outcomes: Arc<Vec<Outcome>> },
    OpenFolder(PathBuf),
}
