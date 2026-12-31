//! What background work tells the app, and stopping it.

use super::{App, Cmd, drive, library, phone, restore, tasks};
use crate::model as merge;

impl App {
    /// Progress, stopping and the last word from background work, whichever
    /// part of the app started it.
    pub(super) fn task_step(&mut self, msg: tasks::Msg) -> Vec<Cmd> {
        match msg {
            tasks::Msg::Progress(kind, done, total) => {
                self.library.tasks.progress(kind, done, total);
            }
            tasks::Msg::Fetching(kind, done, total) => {
                self.library.tasks.fetching(kind, (done, total));
            }
            tasks::Msg::Stop(kind) if kind.stoppable() => return self.stop(kind),
            tasks::Msg::Stop(_) => {}
            tasks::Msg::Say(what) => self.library.notice = Some(what),
            tasks::Msg::Dismiss => self.library.notice = None,
        }
        Vec::new()
    }

    /// Asks whichever part of the app runs the work to stop it.
    fn stop(&mut self, kind: tasks::Kind) -> Vec<Cmd> {
        self.library.tasks.stopping(kind);
        self.library.forget_studies(kind);
        match kind {
            tasks::Kind::Compare | tasks::Kind::Import => {
                self.merge_step(merge::Msg::CancelRequested)
            }
            tasks::Kind::Drive => self.drive_step(drive::Msg::Cancel),
            tasks::Kind::Phone => self.phone_step(phone::Msg::Cancel),
            tasks::Kind::Restore => vec![Cmd::Restore(restore::Cmd::Stop)],
            _ => vec![Cmd::Library(library::Cmd::Stop(kind))],
        }
    }
}
