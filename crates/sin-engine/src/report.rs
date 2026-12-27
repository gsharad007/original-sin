use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use sin_core::{Action, CopyJob, Doubt, SkipReason, is_clip_of};

use crate::absolve::Outcome;
use crate::unreadable::Unreadable;

const HEADER: [&str; 6] = ["takeout", "action", "why", "related", "destination", "result"];

/// Writes the actions and how each went as CSV, then the files that could
/// not be read and why.
///
/// # Errors
///
/// Fails when a row cannot be written.
pub fn write_report(
    out: impl Write,
    (actions, unreadable): (&[Action], &[Unreadable]),
    outcomes: &[Outcome],
) -> csv::Result<()> {
    let by_source: BTreeMap<&Path, &Outcome> =
        outcomes.iter().map(|o| (o.job.from.as_path(), o)).collect();
    let rows = actions.iter().map(|action| row(action, &by_source, !outcomes.is_empty()));
    let rows = std::iter::once(HEADER.map(str::to_owned)).chain(rows);
    let mut writer = csv::Writer::from_writer(out);
    rows.chain(unreadable.iter().map(unreadable_row))
        .try_for_each(|row| writer.write_record(row))?;
    writer.flush().map_err(csv::Error::from)
}

fn row(action: &Action, outcomes: &BTreeMap<&Path, &Outcome>, executed: bool) -> [String; 6] {
    match action {
        Action::Copy(job) => copy_row(job, outcomes.get(job.from.as_path()).copied(), executed),
        Action::Skip { path, why } => skip_row(path, why),
        Action::Decide { path, doubt, candidates } => decide_row(path, *doubt, candidates),
    }
}

fn unreadable_row(file: &Unreadable) -> [String; 6] {
    let none = String::new;
    [shown(&file.path), "unreadable".into(), file.reason.clone(), none(), none(), none()]
}

fn copy_row(job: &CopyJob, outcome: Option<&Outcome>, executed: bool) -> [String; 6] {
    let reason = "no original in library".to_owned();
    let result = result_of(outcome, executed);
    [shown(&job.from), "copy".into(), reason, String::new(), shown(&job.to), result]
}

fn skip_row(path: &Path, why: &SkipReason) -> [String; 6] {
    let (reason, related) = skip_reason(path, why);
    [shown(path), "skip".into(), reason.into(), related, String::new(), String::new()]
}

fn decide_row(path: &Path, doubt: Doubt, candidates: &[PathBuf]) -> [String; 6] {
    let related = candidates.iter().map(|c| shown(c)).collect::<Vec<_>>().join("; ");
    [
        shown(path),
        "undecided".into(),
        doubt_name(doubt).into(),
        related,
        String::new(),
        String::new(),
    ]
}

fn result_of(outcome: Option<&Outcome>, executed: bool) -> String {
    match (outcome, executed) {
        (Some(Outcome { result: Ok(done), .. }), _) => copied_text(done.details_kept),
        (Some(Outcome { result: Err(error), .. }), _) => format!("failed: {error}"),
        (None, true) => "not attempted".into(),
        (None, false) => String::new(),
    }
}

fn copied_text(details_kept: bool) -> String {
    if details_kept { "copied, details kept beside it" } else { "copied" }.into()
}

fn skip_reason(path: &Path, why: &SkipReason) -> (&'static str, String) {
    match why {
        SkipReason::Covered { by } if is_clip_of(path, by) => {
            ("clip held by an existing motion photo", shown(by))
        }
        SkipReason::Redundant { of } if is_clip_of(path, of) => {
            ("clip held by a motion photo in the Takeout", shown(of))
        }
        SkipReason::Covered { by } => ("original exists (identical bytes)", shown(by)),
        SkipReason::Redundant { of } => ("duplicate inside Takeout", shown(of)),
        SkipReason::LeftOut => ("left out by the reviewer", String::new()),
        SkipReason::KeptOriginal => ("reviewer kept the original", String::new()),
    }
}

const fn doubt_name(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::Burst => "taken at the same moment as an existing photo",
        Doubt::Same => "same shot as an existing photo, but not the same file",
        Doubt::BinnedHere => "the library holds it only in a phone's bin",
        Doubt::BinnedThere => "it is in the bin of Google Photos",
        Doubt::Lookalike => "looks like an existing photo",
        Doubt::Recording => "started recording at the same second as an existing video",
        Doubt::Poorer => "a better version of it is in the Takeout",
        Doubt::Richer => "Takeout copy is higher quality than your original",
    }
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests;
