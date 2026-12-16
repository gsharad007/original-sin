use sin_engine::Progress;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::findings::Findings;
use super::message::{Msg, ScanEnd};
use super::setup::Setup;

/// The scan, under way.
#[derive(Debug)]
pub struct Scanning {
    /// What is scanned, and how.
    pub request: ScanRequest,
    /// How far the scan has got.
    pub progress: Option<Progress>,
    /// Whether the user has asked it to stop.
    pub cancelling: bool,
}

impl Scanning {
    /// The scan of this request, just started.
    #[must_use]
    pub const fn new(request: ScanRequest) -> Self {
        Self { request, progress: None, cancelling: false }
    }

    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Progress(progress) => keep(Self { progress: Some(progress), ..self }),
            Msg::CancelRequested if !self.cancelling => {
                (Screen::Scanning(Self { cancelling: true, ..self }), vec![Cmd::Cancel])
            }
            Msg::ScanEnded(end) => self.end(end),
            _ => keep(self),
        }
    }

    fn end(self, end: ScanEnd) -> (Screen, Vec<Cmd>) {
        let screen = match end {
            ScanEnd::Done(scan) => Screen::Findings(Box::new(Findings::new(*scan, self.request))),
            ScanEnd::Cancelled => Screen::Setup(Setup::from_request(self.request, None)),
            ScanEnd::Failed(reason) => {
                Screen::Setup(Setup::from_request(self.request, Some(reason)))
            }
        };
        (screen, vec![])
    }
}

const fn keep(scanning: Scanning) -> (Screen, Vec<Cmd>) {
    (Screen::Scanning(scanning), vec![])
}
