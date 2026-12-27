use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use sin_core::{Action, CopyJob, Doubt, SkipReason, Verdict, is_clip_of};

use crate::absolve::Outcome;
use crate::scan::Scan;
use crate::unreadable::Unreadable;

mod judged;

use judged::Judged;

/// What became of each file, then what it was judged by: one thing in each
/// column, so that none has to be guessed from another.
const HEADER: [&str; 11] = [
    "takeout",
    "action",
    "why",
    "related",
    "destination",
    "result",
    "judgement",
    "decision",
    "quality",
    "takeout hash",
    "related hash",
];

/// Writes the actions and how each went as CSV, then the files that could
/// not be read and why. Without `outcomes` nothing was asked to be copied;
/// with some, a copy that has none was not reached.
///
/// # Errors
///
/// Fails when a row cannot be written.
pub fn write_report(
    out: impl Write,
    (scan, actions): (&Scan, &[Action]),
    outcomes: Option<&[Outcome]>,
) -> csv::Result<()> {
    let judged = Judged::of(scan);
    let went = outcomes.map(went);
    let copied = actions
        .iter()
        .map(|action| [&row(action, &judged, went.as_ref())[..], &judged.of_file(action)].concat());
    let unread = scan.unreadable.iter().map(unreadable_row);
    let mut rows = std::iter::once(HEADER.map(str::to_owned).to_vec()).chain(copied).chain(unread);
    let mut writer = csv::Writer::from_writer(out);
    rows.try_for_each(|row| writer.write_record(row))?;
    writer.flush().map_err(csv::Error::from)
}

/// What became of each copy tried, by the file it is of.
type Went<'a> = BTreeMap<&'a Path, &'a Outcome>;

fn went(outcomes: &[Outcome]) -> Went<'_> {
    outcomes.iter().map(|outcome| (outcome.job.from.as_path(), outcome)).collect()
}

fn row(action: &Action, judged: &Judged<'_>, went: Option<&Went<'_>>) -> [String; 6] {
    match action {
        Action::Copy(job) => copy_row(job, judged.verdict(&job.from), went),
        Action::Skip { path, why } => skip_row(path, (why, judged.verdict(path))),
        Action::Decide { path, doubt, candidates } => decide_row(path, *doubt, candidates),
    }
}

fn unreadable_row(file: &Unreadable) -> Vec<String> {
    let mut row = vec![shown(&file.path), "unreadable".into(), file.reason.clone()];
    row.resize(HEADER.len(), String::new());
    row
}

fn copy_row(job: &CopyJob, verdict: Option<&Verdict>, went: Option<&Went<'_>>) -> [String; 6] {
    let (reason, related) = match verdict {
        Some(Verdict::Review { doubt, candidates }) => (doubt_name(*doubt), all(candidates)),
        Some(Verdict::Redundant { of }) => ("copied instead of the file it duplicates", shown(of)),
        _ => ("no original in library", String::new()),
    };
    let result = went.map(|went| result_of(went.get(job.from.as_path()).copied()));
    let result = result.unwrap_or_default();
    [shown(&job.from), "copy".into(), reason.into(), related, shown(&job.to), result]
}

fn skip_row(path: &Path, (why, verdict): (&SkipReason, Option<&Verdict>)) -> [String; 6] {
    let (reason, related) = skip_reason(path, why);
    let related = match (why, verdict) {
        (SkipReason::KeptOriginal, Some(Verdict::Review { candidates, .. })) => all(candidates),
        _ => related,
    };
    [shown(path), "skip".into(), reason.into(), related, String::new(), String::new()]
}

fn decide_row(path: &Path, doubt: Doubt, candidates: &[PathBuf]) -> [String; 6] {
    [
        shown(path),
        "undecided".into(),
        doubt_name(doubt).into(),
        all(candidates),
        String::new(),
        String::new(),
    ]
}

fn result_of(outcome: Option<&Outcome>) -> String {
    match outcome.map(|outcome| &outcome.result) {
        Some(Ok(done)) => copied_text(done.details_kept),
        Some(Err(error)) => format!("failed: {error}"),
        None => "not attempted".into(),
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
        Doubt::TuckedAway => "the library holds it only in a hidden folder or a zip",
        Doubt::BinnedThere => "it is in the bin of Google Photos",
        Doubt::Lookalike => "looks like an existing photo",
        Doubt::Recording => "started recording at the same second as an existing video",
        Doubt::Poorer => "a better version of it is in the Takeout",
        Doubt::Richer => "Takeout copy is higher quality than your original",
    }
}

fn all(paths: &[PathBuf]) -> String {
    paths.iter().map(|path| shown(path)).collect::<Vec<_>>().join("; ")
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests;
