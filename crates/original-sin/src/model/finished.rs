use std::sync::Arc;

use sin_core::Action;
use sin_engine::Outcome;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::message::Msg;
use super::setup::Setup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub copied: usize,
    pub failed: usize,
    pub left_out: usize,
    pub bytes: u64,
    pub restored: usize,
}

#[derive(Debug)]
pub struct Finished {
    pub request: ScanRequest,
    pub actions: Vec<Action>,
    pub outcomes: Arc<Vec<Outcome>>,
}

impl Finished {
    #[must_use]
    pub fn new(request: ScanRequest, actions: Vec<Action>, outcomes: Vec<Outcome>) -> Self {
        Self { request, actions, outcomes: Arc::new(outcomes) }
    }

    #[must_use]
    pub fn summary(&self) -> Summary {
        let planned = self.actions.iter().filter(|a| matches!(a, Action::Copy(_))).count();
        let (done, failed): (Vec<_>, Vec<_>) = self.outcomes.iter().partition(|o| o.result.is_ok());
        Summary {
            copied: done.len(),
            failed: failed.len(),
            left_out: planned.saturating_sub(self.outcomes.len()),
            bytes: done.iter().map(|o| o.job.bytes).sum(),
            restored: done
                .iter()
                .filter(|o| o.result.as_ref().is_ok_and(|c| c.metadata_restored))
                .count(),
        }
    }

    #[expect(clippy::needless_pass_by_value, reason = "every screen handler takes Msg by value")]
    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::ExportReport => {
                let report = Cmd::SaveReport {
                    actions: self.actions.clone(),
                    outcomes: Arc::clone(&self.outcomes),
                };
                (Screen::Finished(self), vec![report])
            }
            Msg::OpenLibrary => {
                let open = Cmd::OpenFolder(self.request.library.clone());
                (Screen::Finished(self), vec![open])
            }
            Msg::Restart => (Screen::Setup(Setup::from_request(self.request, None)), vec![]),
            _ => (Screen::Finished(self), vec![]),
        }
    }
}
