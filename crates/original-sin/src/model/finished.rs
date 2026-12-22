use std::sync::Arc;

use sin_core::Action;
use sin_engine::Outcome;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::message::Msg;
use super::setup::Setup;

/// What the copying did, in numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// Files copied.
    pub copied: usize,
    /// Files that could not be copied.
    pub failed: usize,
    /// Files planned but not reached, as the work was stopped.
    pub left_out: usize,
    /// The bytes copied.
    pub bytes: u64,
    /// Files copied with their sidecar's details written into them.
    pub restored: usize,
}

/// The copying done.
#[derive(Debug)]
pub struct Finished {
    /// What was merged, and how.
    pub request: ScanRequest,
    /// What was planned for each Takeout file.
    pub actions: Vec<Action>,
    /// How many Takeout files the scan could not read.
    pub unread: usize,
    /// What became of each copy.
    pub outcomes: Arc<Vec<Outcome>>,
}

impl Finished {
    /// The end of copying, with what became of each file.
    #[must_use]
    pub fn new(request: ScanRequest, actions: Vec<Action>, outcomes: Vec<Outcome>) -> Self {
        Self { request, actions, unread: 0, outcomes: Arc::new(outcomes) }
    }

    /// The numbers to show.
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

    /// Whether every Takeout file is now in the library: none failed, was
    /// left out or could not be read, and none still waits for a choice.
    #[must_use]
    pub fn all_in(&self) -> bool {
        let Summary { failed, left_out, .. } = self.summary();
        let waiting = self.actions.iter().any(|a| matches!(a, Action::Decide { .. }));
        failed + left_out + self.unread == 0 && !waiting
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
