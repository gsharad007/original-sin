use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::findings::Findings;
use super::message::{Msg, ScanEnd};
use super::setup::Setup;
use super::under_way::UnderWay;

/// The scan, under way.
#[derive(Debug)]
pub struct Scanning {
    /// What is scanned, and how.
    pub request: ScanRequest,
    /// How far the scan has got, and whether the user has asked it to stop.
    pub under_way: UnderWay,
}

impl Scanning {
    /// The scan of this request, just started.
    #[must_use]
    pub const fn new(request: ScanRequest) -> Self {
        Self { request, under_way: UnderWay::STARTED }
    }

    pub(super) fn on(mut self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match self.under_way.take(msg) {
            Ok(commands) => (Screen::Scanning(self), commands),
            Err(Msg::ScanEnded(end)) => self.end(end),
            Err(_) => keep(self),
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
