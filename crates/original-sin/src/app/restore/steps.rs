//! What the app does as a restore is asked for, agreed to and done.

use std::path::{Path, PathBuf};

use sin_backup::{Found, Summary};

use super::{Cmd, Look, Msg, Report, Restore, Route};
use crate::app::library::backup::{Place, failures, files};
use crate::app::library::load;
use crate::app::tasks::Kind;
use crate::app::{App, Cmd as AppCmd};
use crate::model::{self as merge, Screen, Side};

/// What the status line calls the comparison before a restore.
const COMPARING: &str = "Comparing with the backup";

impl App {
    pub(in crate::app) fn restore_step(&mut self, msg: Msg) -> Vec<AppCmd> {
        let command = match msg {
            Msg::Open => self.open_restore(),
            Msg::Close => self.close_restore(),
            Msg::Start => self.start_restore(),
            Msg::Done(report) => return self.restored(&report),
            other => self.restore_answer(other),
        };
        command.map(AppCmd::Restore).into_iter().collect()
    }

    /// What is said in the dialog, while it is open.
    fn restore_answer(&mut self, msg: Msg) -> Option<Cmd> {
        match msg {
            Msg::Browse(end) => Some(Cmd::PickFolder(end)),
            Msg::Compared(look, result) => self.compared(&look, result),
            Msg::Want(part, on) => self.restore.as_mut()?.want(part, on),
            other => self.look_again(other),
        }
    }

    /// Compares what the dialog now asks to.
    fn look_again(&mut self, msg: Msg) -> Option<Cmd> {
        let restore = self.restore.as_mut()?;
        match msg {
            Msg::Picked(end, folder) => restore.take(end, folder),
            _ => restore.deep = true,
        }
        self.compare_backup()
    }

    /// Takes in how the two compare. If that was stopped, or another folder
    /// was picked meanwhile, those now in the dialog are compared.
    fn compared(&mut self, look: &Look, result: Result<Option<Found>, String>) -> Option<Cmd> {
        self.library.tasks.finish(Kind::Restore);
        let restore = self.restore.as_mut()?;
        let found = result.transpose().filter(|_| restore.look().as_ref() == Some(look));
        if found.is_none() {
            return self.compare_backup();
        }
        restore.found = found;
        None
    }

    /// Opens the dialog with what is known of this library's backup, and
    /// compares the two if that is enough to.
    fn open_restore(&mut self) -> Option<Cmd> {
        if let Some(why) = self.no_restore_now() {
            self.library.notice = Some(why);
            return None;
        }
        let library = self.library_root();
        let backup = library.as_ref().and_then(|root| self.backup_of(root));
        self.restore = Some(Restore { backup, library, ..Restore::default() });
        self.compare_backup()
    }

    fn backup_of(&self, root: &Path) -> Option<PathBuf> {
        self.library.backups.newest(root).map(|place| place.folder.clone())
    }

    /// Why a restore cannot start now, if it cannot.
    fn no_restore_now(&self) -> Option<String> {
        let busy = self.importing().then(|| "Finish the import first.".to_owned());
        busy.or_else(|| self.library.tasks.why_not(Kind::Restore))
    }

    const fn importing(&self) -> bool {
        !matches!(self.merge.screen, Screen::Setup(_) | Screen::Finished(_))
    }

    /// Compares the two folders, once the comparison of those before them
    /// has stopped.
    fn compare_backup(&mut self) -> Option<Cmd> {
        let look = self.restore.as_ref()?.look()?;
        if self.library.tasks.is_running(Kind::Restore) {
            return Some(self.stop_restore());
        }
        self.library.tasks.start_named(Kind::Restore, COMPARING, 0);
        Some(Cmd::Compare(look))
    }

    /// Closes the dialog, stopping the comparison if it goes on.
    fn close_restore(&mut self) -> Option<Cmd> {
        self.restore = None;
        self.library.tasks.is_running(Kind::Restore).then(|| self.stop_restore())
    }

    pub(in crate::app) fn stop_restore(&mut self) -> Cmd {
        self.library.tasks.stopping(Kind::Restore);
        Cmd::Stop
    }

    /// Brings back what was asked for, once that has been agreed to.
    fn start_restore(&mut self) -> Option<Cmd> {
        let (route, order) = self.restore.as_ref()?.order()?;
        let count = order.missing.len() + order.replacing.len();
        if count == 0 || !self.library.tasks.start(Kind::Restore, count) {
            return None;
        }
        self.restore = None;
        Some(Cmd::BringBack { route, order })
    }

    /// Says how it went, notes where the library is backed up, and shows
    /// it as it now is.
    fn restored(&mut self, report: &Report) -> Vec<AppCmd> {
        self.library.tasks.finish(Kind::Restore);
        let commands = (report.brought() > 0).then(|| {
            self.note_backup(&report.route);
            self.show_restored(report.route.library.clone())
        });
        self.library.notice = Some(told(report));
        commands.unwrap_or_default()
    }

    /// A library that is not backed up anywhere yet is from now on backed
    /// up where it came from.
    fn note_backup(&mut self, Route { backup, library }: &Route) {
        if self.library.backups.of(library).is_empty() {
            let place = Place { folder: backup.clone(), last: None };
            self.library.backups.add(library.clone(), place);
        }
    }

    /// Reads the library again if it is the one open, or else opens it,
    /// unless an import into another is under way.
    fn show_restored(&mut self, library: PathBuf) -> Vec<AppCmd> {
        if self.library.root.as_ref() == Some(&library) {
            self.read_restored()
        } else if self.importing() {
            Vec::new()
        } else {
            self.open_restored(library)
        }
    }

    fn open_restored(&mut self, library: PathBuf) -> Vec<AppCmd> {
        let mut commands = self.merge_step(merge::Msg::Restart);
        commands.extend(self.merge_step(merge::Msg::Picked(Side::Library, library)));
        commands
    }

    fn read_restored(&mut self) -> Vec<AppCmd> {
        // WHY: a reading under way may have passed these already
        self.library.noticed |= self.library.tasks.is_running(Kind::Open);
        self.library.arriving = None;
        let reload = self.library.on(load::Msg::Reload.into());
        reload.into_iter().map(AppCmd::Library).collect()
    }
}

/// What to tell the user about a restore.
pub(crate) fn told(report: &Report) -> String {
    match &report.result {
        Ok(summary) => {
            let said = went(summary, &report.route.backup);
            failures(&summary.failed, "brought back") + &said + aside(summary.replaced)
        }
        Err(why) => format!("Nothing was brought back: {why}"),
    }
}

fn went(summary: &Summary, backup: &Path) -> String {
    let copied = files(summary.added + summary.replaced);
    let copied = format!("{copied} brought back from {}", backup.display());
    if summary.stopped {
        format!("Restore stopped. {copied} before it did.")
    } else {
        format!("{copied}, each read back and checked.")
    }
}

/// Where the library's own files went, if any were in the way.
const fn aside(replaced: usize) -> &'static str {
    if replaced == 0 { "" } else { ASIDE }
}

const ASIDE: &str =
    " What they took the place of is kept in .original-sin/replaced in the library.";
