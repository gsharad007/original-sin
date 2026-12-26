//! Backing the library up to other folders, usually on other disks.
//!
//! Each library remembers its own backup folders and when it was last
//! backed up to each completely, so two libraries never share one by
//! mistake. They are gone through one after another, all of them or one
//! picked, and if the user wants so after every import.

use std::path::{Path, PathBuf};

use sin_backup::{OWN_FOLDER, Summary};

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

mod places;
pub(crate) use places::{Backups, Place};

use places::Due;

const ALL_READ: &str = "Every copy was read back and checked.";
const NEW_READ: &str = "The new copies were read back and checked, those already there only by \
                        size and time: Check every copy, in the Backup menu, reads them all.";

/// How a backup went.
#[derive(Debug)]
pub struct Report {
    pub library: PathBuf,
    pub folder: PathBuf,
    /// When it ran, starting with the day: `2026-12-09 10-00 UTC`.
    pub when: String,
    /// Whether the copies already there were compared too.
    pub deep: bool,
    pub result: Result<Summary, String>,
}

#[derive(Debug)]
pub enum Msg {
    /// Back up to every folder chosen before, choosing one the first time.
    /// Deep also compares every copy already there with the library.
    Run {
        deep: bool,
    },
    /// Back up to this folder only.
    To(PathBuf, bool),
    /// Choose one more folder, then back up there.
    Choose,
    /// No longer back up to this folder. What is there stays.
    Forget(PathBuf),
    /// Whether to back up after every import.
    AfterImport(bool),
    Done(Box<Report>),
}

impl Library {
    pub(super) fn backup(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Run { deep } => self.back_up_everywhere(deep),
            Msg::To(folder, deep) => self.back_up_here(vec![folder], deep),
            Msg::Choose => vec![Cmd::PickFolder(Purpose::Backup)],
            Msg::Done(report) => self.backed_up(&report),
            Msg::AfterImport(on) => self.no_command(|library| library.backups.after_import = on),
            Msg::Forget(folder) => self.no_command(|library| library.forget_backup(&folder)),
        }
    }

    /// This library's backups; none until one has been chosen.
    pub fn backup_places(&self) -> &[Place] {
        self.root.as_ref().map_or(&[], |root| self.backups.of(root))
    }

    /// Makes `folder` one of this library's backups and backs up there.
    pub(super) fn back_up_to(&mut self, folder: PathBuf) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.backups.add(root, Place { folder: folder.clone(), last: None });
        self.back_up_here(vec![folder], false)
    }

    fn forget_backup(&mut self, folder: &Path) {
        if let Some(root) = &self.root {
            self.backups.forget(root, folder);
        }
    }

    fn back_up_everywhere(&mut self, deep: bool) -> Vec<Cmd> {
        let folders = folders(self.backup_places());
        if folders.is_empty() {
            return vec![Cmd::PickFolder(Purpose::Backup)];
        }
        self.back_up_here(folders, deep)
    }

    /// Backs up what an import into `library` brought, if the user wants
    /// that, whether or not it is the library shown: at once, or once the
    /// backup under way has ended.
    pub(crate) fn back_up_after_import(&mut self, library: &Path) -> Vec<Cmd> {
        let folders = folders(self.backups.of(library));
        let wanted = self.backups.after_import && !folders.is_empty();
        match (wanted, self.tasks.can_start(Kind::Backup)) {
            (true, true) => self.start_backups(library, (folders, false)),
            (true, false) => self.no_command(|shown| shown.back_up_later(library)),
            (false, _) => Vec::new(),
        }
    }

    /// Backs the library up after the backup under way, or says what else
    /// is in the way.
    fn back_up_later(&mut self, library: &Path) {
        let Some(why) = self.tasks.clash(Kind::Backup) else { return self.backups.again(library) };
        let said = self.notice.take().map(|said| said + " ").unwrap_or_default();
        self.notice = Some(format!("{said}It is not backed up yet: {why}"));
    }

    /// Backs the library shown up to each folder in turn.
    fn back_up_here(&mut self, folders: Vec<PathBuf>, deep: bool) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        if let Some(why) = self.tasks.why_not(Kind::Backup) {
            self.notice = Some(why);
            return Vec::new();
        }
        self.start_backups(&root, (folders, deep))
    }

    fn start_backups(&mut self, library: &Path, due: (Vec<PathBuf>, bool)) -> Vec<Cmd> {
        self.backups.line_up(library, due);
        self.next_backup().into_iter().collect()
    }

    fn next_backup(&mut self) -> Option<Cmd> {
        let Due { library, folder, deep } = self.backups.next()?;
        self.tasks.start(Kind::Backup, 0);
        Some(Cmd::Backup { root: library, to: folder, deep })
    }

    fn backed_up(&mut self, report: &Report) -> Vec<Cmd> {
        self.tasks.finish(Kind::Backup);
        self.notice = Some(self.backups.note(report, told(report)));
        self.next_backup().into_iter().collect()
    }
}

fn folders(places: &[Place]) -> Vec<PathBuf> {
    places.iter().map(|place| place.folder.clone()).collect()
}

/// What to tell the user about a backup.
pub(crate) fn told(report: &Report) -> String {
    let folder = report.folder.display();
    let summary = match &report.result {
        Ok(summary) => summary,
        Err(why) => return format!("Nothing was backed up to {folder}: {why}"),
    };
    let said = if summary.stopped {
        let copied = files(summary.added + summary.replaced);
        format!("Backup stopped. {copied} copied to {folder} before it did.")
    } else {
        let [added, replaced, unchanged] =
            [summary.added, summary.replaced, summary.unchanged].map(text::count);
        format!(
            "Backed up to {folder}: {added} new, {replaced} changed, {unchanged} already \
                there. {}",
            if report.deep || summary.unchanged == 0 { ALL_READ } else { NEW_READ }
        )
    };
    failures(&summary.failed, "backed up") + &said + &kept(summary.replaced)
}

/// Where the earlier copies of changed files went, if any changed.
fn kept(replaced: usize) -> String {
    if replaced == 0 {
        return String::new();
    }
    format!(" The earlier copies of changed files are in {OWN_FOLDER}.")
}

pub(crate) fn files(count: usize) -> String {
    if count == 1 { "1 file".to_owned() } else { format!("{} files", text::count(count)) }
}

/// The files that could not be, say, backed up, the first five named: told
/// before all else, as the bar shows how a long notice starts.
pub(crate) fn failures(failed: &[(PathBuf, String)], what: &str) -> String {
    if failed.is_empty() {
        return String::new();
    }
    let named: Vec<String> =
        failed.iter().take(5).map(|(path, why)| format!("{} ({why})", name(path))).collect();
    let more = failed.len().saturating_sub(5);
    let more = if more > 0 { format!(" and {} more", text::count(more)) } else { String::new() };
    format!("{} could not be {what}: {}{more}. ", files(failed.len()), named.join(", "))
}

fn name(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests;
