use sin_core::Action;
use sin_engine::Progress;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::finished::Finished;
use super::message::Msg;

#[derive(Debug)]
pub struct Absolving {
    pub request: ScanRequest,
    pub actions: Vec<Action>,
    pub progress: Option<Progress>,
    pub cancelling: bool,
}

impl Absolving {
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
