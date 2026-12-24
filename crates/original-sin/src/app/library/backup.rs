//! Backing the library up to another folder, usually on another disk.
//!
//! Each library remembers its own backup folder and when it was last
//! backed up completely, so two libraries never share one by mistake.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sin_backup::{OWN_FOLDER, Summary};

use super::tools::Purpose;
use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

/// Where a library is backed up, and the day it last was in full.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub last: Option<String>,
}

/// Each library's backup, by the library's folder.
pub(crate) type Backups = BTreeMap<PathBuf, Place>;

/// How a backup went.
#[derive(Debug)]
pub struct Report {
    pub library: PathBuf,
    pub folder: PathBuf,
    /// When it ran, starting with the day: `2026-12-09 10-00 UTC`.
    pub when: String,
    pub result: Result<Summary, String>,
}

#[derive(Debug)]
pub enum Msg {
    /// Back up to the folder chosen before, choosing one the first time.
    /// Deep also compares every copy already there with the library.
    Run {
        deep: bool,
    },
    /// Choose another folder, then back up there.
    Choose,
    Done(Box<Report>),
}

impl Library {
    pub(super) fn backup(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Run { deep } => {
                let folder = self.backup_place().map(|place| place.folder.clone());
                folder.map_or_else(
                    || vec![Cmd::PickFolder(Purpose::Backup)],
                    |folder| self.start_backup(folder, deep),
                )
            }
            Msg::Choose => vec![Cmd::PickFolder(Purpose::Backup)],
            Msg::Done(report) => self.no_command(|library| library.backed_up(&report)),
        }
    }

    /// This library's backup, once one has been chosen.
    pub fn backup_place(&self) -> Option<&Place> {
        self.backups.get(self.root.as_ref()?)
    }

    /// Makes `folder` this library's backup and backs up there.
    pub(super) fn back_up_to(&mut self, folder: PathBuf) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.backups.insert(root, Place { folder: folder.clone(), last: None });
        self.start_backup(folder, false)
    }

    fn start_backup(&mut self, to: PathBuf, deep: bool) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.start(Kind::Backup, 0, Cmd::Backup { root, to, deep })
    }

    fn backed_up(&mut self, report: &Report) {
        self.tasks.finish(Kind::Backup);
        self.notice = Some(told(report));
        let complete = report.result.as_ref().is_ok_and(|s| s.failed.is_empty() && !s.stopped);
        let place = self.backups.get_mut(&report.library);
        if let Some(place) = place.filter(|place| complete && place.folder == report.folder) {
            place.last = report.when.get(..10).map(str::to_owned);
        }
    }
}

/// What to tell the user about a backup.
pub(crate) fn told(report: &Report) -> String {
    let folder = report.folder.display();
    let summary = match &report.result {
        Ok(summary) => summary,
        Err(why) => return format!("Nothing was backed up: {why}"),
    };
    let said = if summary.stopped {
        let copied = files(summary.added + summary.replaced);
        format!("Backup stopped. {copied} copied to {folder} before it did.")
    } else {
        let [added, replaced, unchanged] =
            [summary.added, summary.replaced, summary.unchanged].map(text::count);
        format!(
            "Backed up to {folder}: {added} new, {replaced} changed, {unchanged} already \
                there. Every copy was read back and checked."
        )
    };
    said + &kept(summary.replaced) + &failures(&summary.failed, "backed up")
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

/// The files that could not be, say, backed up, the first five named.
pub(crate) fn failures(failed: &[(PathBuf, String)], what: &str) -> String {
    if failed.is_empty() {
        return String::new();
    }
    let named: Vec<String> =
        failed.iter().take(5).map(|(path, why)| format!("{} ({why})", name(path))).collect();
    let more = failed.len().saturating_sub(5);
    let more = if more > 0 { format!(" and {} more", text::count(more)) } else { String::new() };
    format!(" {} could not be {what}: {}{more}.", files(failed.len()), named.join(", "))
}

fn name(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests;
