use sin_core::Action;
use sin_engine::Progress;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::finished::Finished;
use super::message::Msg;

/// The copying, under way.
#[derive(Debug)]
pub struct Absolving {
    /// What is merged, and how.
    pub request: ScanRequest,
    /// What was planned for each Takeout file.
    pub actions: Vec<Action>,
    /// How far the copying has got.
    pub progress: Option<Progress>,
    /// Whether the user has asked it to stop.
    pub cancelling: bool,
}

impl Absolving {
    /// The copying of this plan, just started.
    #[must_use]
    pub const fn new(request: ScanRequest, actions: Vec<Action>) -> Self {
        Self { request, actions, progress: None, cancelling: false }
    }

    pub(super) fn on(self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match msg {
            Msg::Progress(progress) => keep(Self { progress: Some(progress), ..self }),
            Msg::CancelRequested if !self.cancelling => {
                (Screen::Absolving(Self { cancelling: true, ..self }), vec![Cmd::Cancel])
            }
            Msg::Absolved(outcomes) => {
                (Screen::Finished(Finished::new(self.request, self.actions, outcomes)), vec![])
            }
            _ => keep(self),
        }
    }
}

const fn keep(absolving: Absolving) -> (Screen, Vec<Cmd>) {
    (Screen::Absolving(absolving), vec![])
}
