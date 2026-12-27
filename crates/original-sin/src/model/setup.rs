use std::path::PathBuf;

use sin_core::{Layout, Roots};
use sin_engine::{Parts, Thoroughness};

use super::Screen;
use super::command::{Cmd, ScanRequest, Side};
use super::message::{Msg, Seen};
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
    /// Whether the user chose the layout, rather than the folders the
    /// library has already.
    pub by_hand: bool,
    /// How hard the scan looks for copies.
    pub depth: Thoroughness,
    /// The zips of the export that the zip chosen is of, once found.
    pub parts: Parts,
    /// Whether to merge all of them, not only the one chosen.
    pub whole: bool,
    /// Whether to read every file again, changed or not.
    pub again: bool,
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
            by_hand: false,
            depth: Thoroughness::Quick,
            parts: Parts { zips: Vec::new(), missing: Vec::new() },
            whole: true,
            again: false,
            problem: None,
        }
    }

    /// The choices of an earlier request, with why it stopped, if it did.
    #[must_use]
    pub fn from_request(request: ScanRequest, problem: Option<String>) -> Self {
        let ScanRequest { library, takeout, parts, whole, layout, by_hand, depth, again } = request;
        let (library, takeout) = (Some(library), Some(takeout));
        Self { library, takeout, layout, by_hand, depth, parts, whole, again, problem }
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
            parts: self.parts.clone(),
            whole: self.whole,
            again: self.again,
            layout: self.layout,
            by_hand: self.by_hand,
            depth: self.depth,
        })
    }

    /// Whether all zips of the export chosen would be merged together.
    #[must_use]
    pub fn is_together(&self) -> bool {
        self.request().is_some_and(|request| !request.only().is_empty())
    }

    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Browse(side) => (Screen::Setup(self), vec![Cmd::PickFolder(side)]),
            Msg::BrowseZip => (Screen::Setup(self), vec![Cmd::PickZip]),
            Msg::Picked(side, path) => self.pick(side, path),
            Msg::LibrarySeen(seen) => idle(self.following(&seen)),
            Msg::PartsCounted(zip, parts) if self.takeout.as_ref() == Some(&zip) => {
                idle(Self { parts, ..self })
            }
            Msg::StartScan => self.start(),
            other => idle(self.set(&other)),
        }
    }

    /// The setup with one choice of how to scan and copy made.
    fn set(self, msg: &Msg) -> Self {
        match *msg {
            Msg::ChooseLayout(layout) => Self { layout, by_hand: true, ..self },
            Msg::BringWhole(whole) => Self { whole, ..self },
            Msg::ReadAgain(again) => Self { again, ..self },
            Msg::ChooseDepth(depth) => Self { depth, ..self },
            _ => self,
        }
    }

    fn pick(self, side: Side, path: PathBuf) -> (Screen, Vec<Cmd>) {
        match side {
            Side::Library => {
                let look = Cmd::LookAt(path.clone());
                let library = Some(path);
                (Screen::Setup(Self { library, by_hand: false, problem: None, ..self }), vec![look])
            }
            Side::Takeout => self.pick_takeout(path),
        }
    }

    fn pick_takeout(self, path: PathBuf) -> (Screen, Vec<Cmd>) {
        let next = Self { takeout: Some(path), parts: Parts::default(), problem: None, ..self };
        let count = next.count_parts().into_iter().collect();
        (Screen::Setup(next), count)
    }

    /// What looks for the other zips of the export, if a zip is chosen.
    pub(crate) fn count_parts(&self) -> Option<Cmd> {
        let zip = self.takeout.as_ref()?;
        let is_zip = zip.extension().is_some_and(|end| end.eq_ignore_ascii_case("zip"));
        is_zip.then(|| Cmd::CountParts(zip.clone()))
    }

    /// Takes on the layout the library's folders follow, unless the user
    /// chose another for it.
    fn following(self, seen: &Seen) -> Self {
        let is_mine = self.library.as_ref() == Some(&seen.library) && !self.by_hand;
        let layout = seen.layout.filter(|_| is_mine).unwrap_or(self.layout);
        Self { layout, ..self }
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
