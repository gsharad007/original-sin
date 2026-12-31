//! How the comparison before a restore goes: made anew when the folders
//! change, and ended when the user stops it.

use sin_backup::Found;

use super::{Cmd, Look, Msg, Restore};
use crate::app::App;
use crate::app::tasks::Kind;

/// What the status line calls the comparison before a restore.
const COMPARING: &str = "Comparing with the backup";

impl App {
    /// Compares what the dialog now asks to.
    pub(super) fn look_again(&mut self, msg: Msg) -> Option<Cmd> {
        let restore = self.restore.as_mut()?;
        match msg {
            Msg::Picked(end, folder) => restore.take(end, folder),
            Msg::Deep => restore.deep = true,
            _ => {}
        }
        self.compare_backup()
    }

    /// Takes in how the two compare. If another folder was picked meanwhile,
    /// those now in the dialog are compared.
    pub(super) fn compared(
        &mut self,
        look: &Look,
        result: Result<Option<Found>, String>,
    ) -> Option<Cmd> {
        self.library.tasks.finish(Kind::Restore);
        let restore = self.restore.as_mut()?;
        let is_asked = restore.look().as_ref() == Some(look);
        let found = result.transpose().filter(|_| is_asked);
        if found.is_none() && (restore.again || !is_asked) {
            return self.compare_backup();
        }
        if found.is_some() {
            restore.found = found;
        } else {
            restore.stop();
        }
        None
    }

    /// Compares the two folders, once the comparison of those before them
    /// has stopped.
    pub(super) fn compare_backup(&mut self) -> Option<Cmd> {
        let restore = self.restore.as_mut()?;
        let look = restore.look()?;
        (restore.again, restore.stopped) = (self.library.tasks.is_running(Kind::Restore), false);
        if restore.again {
            return Some(self.stop_restore());
        }
        self.library.tasks.start_named(Kind::Restore, COMPARING, 0);
        Some(Cmd::Compare(look))
    }

    pub(in crate::app) fn stop_restore(&mut self) -> Cmd {
        self.library.tasks.stopping(Kind::Restore);
        Cmd::Stop
    }
}

impl Restore {
    /// Leaves what an earlier comparison told, if there was one, when this
    /// one was stopped.
    const fn stop(&mut self) {
        self.stopped = self.found.is_none();
        self.deep = self.deep && self.stopped;
    }
}
