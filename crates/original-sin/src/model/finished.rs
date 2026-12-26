use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use sin_core::{Action, Gains};
use sin_engine::{Outcome, Unreadable};

use super::Screen;
use super::brings::Brings;
use super::bucket::Stance;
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
    /// Whether it stopped because the disk was full.
    pub full: bool,
    /// The bytes copied.
    pub bytes: u64,
    /// Files copied with details of the Takeout kept beside them.
    pub details_kept: usize,
    /// The albums, people and favourites added.
    pub brings: Brings,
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
    /// Every file the scan could not read, the library's too.
    pub unreadable: Vec<Unreadable>,
    /// What became of each copy.
    pub outcomes: Arc<Vec<Outcome>>,
    /// The albums, people and favourites to add to the library's photos.
    pub gains: Gains,
}

impl Finished {
    /// The end of copying, with what became of each file.
    #[must_use]
    pub fn new(request: ScanRequest, actions: Vec<Action>, outcomes: Vec<Outcome>) -> Self {
        let gains = Gains::new();
        let outcomes = Arc::new(outcomes);
        Self { request, actions, unread: 0, unreadable: Vec::new(), outcomes, gains }
    }

    /// With what of `gains` belongs to photos that made it into the library.
    /// A run stopped early adds only to what it copied: the rest comes with
    /// the next.
    #[must_use]
    pub(super) fn gaining(self, mut gains: Gains) -> Self {
        let copied = self.outcomes.iter().filter(|outcome| outcome.result.is_ok());
        let copied: BTreeSet<&Path> = copied.map(|outcome| outcome.job.to.as_path()).collect();
        let planned: BTreeSet<&Path> = self.planned().collect();
        let stopped = self.outcomes.len() < planned.len();
        let is_old = |photo: &Path| !stopped && !planned.contains(photo);
        gains.retain(|photo, _| copied.contains(photo.as_path()) || is_old(photo.as_path()));
        Self { gains, ..self }
    }

    /// Where each copy planned was to go.
    fn planned(&self) -> impl Iterator<Item = &Path> {
        self.actions.iter().filter_map(|action| match action {
            Action::Copy(job) => Some(job.to.as_path()),
            _ => None,
        })
    }

    /// The numbers to show.
    #[must_use]
    pub fn summary(&self) -> Summary {
        let planned = self.planned().count();
        let (done, failed): (Vec<_>, Vec<_>) = self.outcomes.iter().partition(|o| o.result.is_ok());
        Summary {
            copied: done.len(),
            failed: failed.len(),
            left_out: planned.saturating_sub(self.outcomes.len()),
            full: self.outcomes.last().is_some_and(Outcome::is_out_of_room),
            bytes: done.iter().map(|o| o.job.bytes).sum(),
            details_kept: done
                .iter()
                .filter(|o| o.result.as_ref().is_ok_and(|c| c.details_kept))
                .count(),
            brings: Brings::of(&self.gains),
        }
    }

    /// Whether every Takeout file is now in the library: none failed, was
    /// left out or could not be read, and none still waits for a choice.
    #[must_use]
    pub fn all_in(&self) -> bool {
        let Summary { failed, left_out, .. } = self.summary();
        let waits = |stance| matches!(stance, Stance::Pending | Stance::LeftOut);
        let waiting = self.actions.iter().any(|action| waits(Stance::of(action)));
        failed + left_out + self.unread == 0 && !waiting
    }

    #[expect(clippy::needless_pass_by_value, reason = "every screen handler takes Msg by value")]
    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::ExportReport => {
                let report = Cmd::SaveReport {
                    actions: self.actions.clone(),
                    outcomes: Arc::clone(&self.outcomes),
                    unreadable: self.unreadable.clone(),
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

#[cfg(test)]
mod tests;
