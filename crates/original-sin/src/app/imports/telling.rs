//! What the status line says once an import, or a step on the way to one,
//! has ended.

use std::path::Path;

use crate::app::library::backup::files;
use crate::app::{App, Tab, drive, phone, tasks, unless_none};
use crate::model::{Findings, Finished, Screen, Setup};
use crate::text;

impl App {
    /// What to tell the user when an import or a download ends.
    pub(super) fn told(&self, kind: tasks::Kind) -> Option<String> {
        match kind {
            tasks::Kind::Compare if self.tab != Tab::Import => compared(&self.merge.screen),
            tasks::Kind::Import => imported(&self.merge.screen),
            tasks::Kind::Drive => downloaded(&self.drive.stage),
            tasks::Kind::Phone => phone::told(&self.phone.stage),
            _ => None,
        }
    }
}

impl App {
    /// The phone, camera or service that what is being imported came from,
    /// with each file that did not come over and why, if any did not.
    pub(crate) fn left_behind(&self) -> Option<(&str, &[String])> {
        let source = self.merge.setup_snapshot().takeout?;
        let on_phone = left_on_phone(&self.phone.stage, &source);
        let left = on_phone.or_else(|| left_online(&self.drive.stage, &source));
        left.filter(|(_, failed)| !failed.is_empty())
    }
}

fn left_on_phone<'a>(stage: &'a phone::Stage, source: &Path) -> Option<(&'a str, &'a [String])> {
    match stage {
        phone::Stage::Done { device, staged } if staged.folder == source => {
            Some((device.as_str(), staged.failed.as_slice()))
        }
        _ => None,
    }
}

fn left_online<'a>(stage: &'a drive::Stage, source: &Path) -> Option<(&'a str, &'a [String])> {
    match stage {
        drive::Stage::Done { failed, folder, .. } if folder == source => {
            Some(("Google Drive", failed.as_slice()))
        }
        _ => None,
    }
}

/// How comparing went, for a user who is not looking at it.
fn compared(screen: &Screen) -> Option<String> {
    match screen {
        Screen::Findings(findings) => Some(found(findings)),
        Screen::Setup(Setup { problem: Some(why), .. }) => {
            Some(format!("Could not compare the import with the library: {why}"))
        }
        _ => None,
    }
}

fn found(findings: &Findings) -> String {
    let tally = findings.tally;
    let new = match tally.to_import {
        0 => "The import has nothing new.".to_owned(),
        new => format!("Found {} new to the library.", text::photos(new)),
    };
    format!("{new}{} See Import.", unless_none(tally.undecided, "for you to decide."))
}

fn imported(screen: &Screen) -> Option<String> {
    let Screen::Finished(finished) = screen else { return None };
    let summary = finished.summary();
    let brings = text::brings(summary.brings).map(|brings| format!(" Added {brings}."));
    let said = format!("Imported {}.{}", files(summary.copied), brings.unwrap_or_default());
    Some(said + &missing(finished))
}

/// What did not come in, and where to read which it was.
fn missing(finished: &Finished) -> String {
    let summary = finished.summary();
    let left = text::left_out(summary).map(|left| format!(" {left}.")).unwrap_or_default();
    left + &unless_none(summary.failed, "could not be copied; see Import.")
}

fn downloaded(stage: &drive::Stage) -> Option<String> {
    match stage {
        drive::Stage::Done { saved, failed, .. } => {
            let failed = unless_none(failed.len(), "failed; see Import.");
            Some(format!("Downloaded {} from Google Drive.{failed}", files(*saved)))
        }
        drive::Stage::Failed(why) => Some(format!("Could not download from Google Drive: {why}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
