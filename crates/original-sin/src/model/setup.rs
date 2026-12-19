use std::path::PathBuf;

use sin_core::{Layout, Roots};
use sin_engine::Thoroughness;

use super::Screen;
use super::command::{Cmd, ScanRequest, Side};
use super::message::Msg;
use super::scanning::Scanning;

/// The choices made before a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The library's folder, once chosen.
    pub library: Option<PathBuf>,
    /// The Takeout's folder or zip, once chosen.
    pub takeout: Option<PathBuf>,
    /// How copies are put into dated folders.
    pub layout: Layout,
    /// How hard the scan looks for copies.
    pub depth: Thoroughness,
    /// Why the last scan could not run, if it could not.
    pub problem: Option<String>,
}

impl Default for Setup {
    fn default() -> Self {
        Self::new()
    }
}

impl Setup {
    /// Nothing chosen yet: copies by day, quick scan.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            library: None,
            takeout: None,
            layout: Layout::YearDay,
            depth: Thoroughness::Quick,
            problem: None,
        }
    }

    /// The choices of an earlier request, with why it stopped, if it did.
    #[must_use]
    pub fn from_request(request: ScanRequest, problem: Option<String>) -> Self {
        Self {
            library: Some(request.library),
            takeout: Some(request.takeout),
            layout: request.layout,
            depth: request.depth,
            problem,
        }
    }

    /// Whether one chosen folder holds the other.
    #[must_use]
    pub fn overlaps(&self) -> bool {
        self.library
            .iter()
            .zip(&self.takeout)
            .any(|(library, takeout)| Roots::try_new(library.clone(), takeout.clone()).is_err())
    }

    /// The request to scan, once both folders are chosen and neither holds
    /// the other.
    #[must_use]
    pub fn request(&self) -> Option<ScanRequest> {
        let (library, takeout) = self.library.clone().zip(self.takeout.clone())?;
        (!self.overlaps()).then_some(ScanRequest {
            library,
            takeout,
            layout: self.layout,
            depth: self.depth,
        })
    }

    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Browse(side) => (Screen::Setup(self), vec![Cmd::PickFolder(side)]),
            Msg::BrowseZip => (Screen::Setup(self), vec![Cmd::PickZip]),
            Msg::Picked(side, path) => idle(self.pick(side, path)),
            Msg::ChooseLayout(layout) => idle(Self { layout, ..self }),
            Msg::ChooseDepth(depth) => idle(Self { depth, ..self }),
            Msg::StartScan => self.start(),
            _ => idle(self),
        }
    }

    fn pick(self, side: Side, path: PathBuf) -> Self {
        match side {
            Side::Library => Self { library: Some(path), problem: None, ..self },
            Side::Takeout => Self { takeout: Some(path), problem: None, ..self },
        }
    }

    fn start(self) -> (Screen, Vec<Cmd>) {
        let request = self.request();
        request.map_or_else(
            || idle(self),
            |request| (Screen::Scanning(Scanning::new(request.clone())), vec![Cmd::Scan(request)]),
        )
    }
}

const fn idle(setup: Setup) -> (Screen, Vec<Cmd>) {
    (Screen::Setup(setup), vec![])
}
