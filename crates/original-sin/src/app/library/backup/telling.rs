//! What is told of a backup made.

use sin_backup::{OWN_FOLDER, Summary};

use super::{Report, failures, files};
use crate::text;

pub(super) const ALL_READ: &str = "Every copy was read back and checked.";
pub(super) const NEW_READ: &str = "The new copies were read back and checked, those already there only by \
                        size and time: Check every copy, in the Backup menu, reads them all.";

/// What to tell the user about a backup.
pub(crate) fn told(report: &Report) -> String {
    let folder = report.folder.display();
    let summary = match &report.result {
        Ok(summary) => summary,
        Err(why) => return format!("Nothing was backed up to {folder}: {why}"),
    };
    let copied = files(summary.added + summary.replaced);
    let said = if summary.lost {
        format!(
            "{folder} went away before the backup was done. {copied} copied by then: once it is \
                back, back up again to carry on from there."
        )
    } else if summary.stopped {
        format!("Backup stopped. {copied} copied to {folder} before it did.")
    } else {
        finished(report, summary)
    };
    failures(&summary.failed, "backed up") + &said + &kept(summary.replaced)
}

fn finished(report: &Report, summary: &Summary) -> String {
    let folder = report.folder.display();
    let [added, replaced, unchanged] =
        [summary.added, summary.replaced, summary.unchanged].map(text::count);
    let read = if report.deep || summary.unchanged == 0 { ALL_READ } else { NEW_READ };
    format!(
        "Backed up to {folder}: {added} new, {replaced} changed, {unchanged} already there. {read}"
    )
}

/// Where the earlier copies of changed files went, if any changed.
fn kept(replaced: usize) -> String {
    if replaced == 0 {
        return String::new();
    }
    format!(" The earlier copies of changed files are in {OWN_FOLDER}.")
}
