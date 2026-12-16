use sin_core::Action;

use super::Screen;
use super::command::{Cmd, ScanRequest};
use super::finished::Finished;
use super::message::Msg;
use super::under_way::UnderWay;

/// The copying, under way.
#[derive(Debug)]
pub struct Absolving {
    /// What is merged, and how.
    pub request: ScanRequest,
    /// What was planned for each Takeout file.
    pub actions: Vec<Action>,
    /// How far the copying has got, and whether the user has asked it to
    /// stop.
    pub under_way: UnderWay,
}

impl Absolving {
    /// The copying of this plan, just started.
    #[must_use]
    pub const fn new(request: ScanRequest, actions: Vec<Action>) -> Self {
        Self { request, actions, under_way: UnderWay::STARTED }
    }

    pub(super) fn on(mut self, msg: Msg) -> (Screen, Vec<Cmd>) {
        match self.under_way.take(msg) {
            Ok(commands) => (Screen::Absolving(self), commands),
            Err(Msg::Absolved(outcomes)) => {
                (Screen::Finished(Finished::new(self.request, self.actions, outcomes)), vec![])
            }
            Err(_) => keep(self),
        }
    }
}

const fn keep(absolving: Absolving) -> (Screen, Vec<Cmd>) {
    (Screen::Absolving(absolving), vec![])
}
