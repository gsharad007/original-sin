use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use sin_core::{Action, CopyJob, Doubt, SkipReason, Tier};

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
    let (reason, related) = skip_reason(why);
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

fn skip_reason(why: &SkipReason) -> (&'static str, String) {
    match why {
        SkipReason::Covered { by, tier: Tier::Exact } => {
            ("original exists (identical bytes)", shown(by))
        }
        SkipReason::Covered { by, tier: Tier::Moment } => {
            ("original exists (same shot)", shown(by))
        }
        SkipReason::Redundant { of } => ("duplicate inside Takeout", shown(of)),
        SkipReason::LeftOut => ("left out by the reviewer", String::new()),
        SkipReason::KeptOriginal => ("reviewer kept the original", String::new()),
    }
}

const fn doubt_name(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::Burst => "taken at the same moment as an existing photo",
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
mod tests {
    use std::io;

    use sin_core::{ContentHash, Tier};

    use super::*;
    use crate::absolve::{Copied, CopyError};

    fn job(name: &str) -> CopyJob {
        CopyJob {
            from: PathBuf::from(format!("Takeout\\{name}")),
            to: PathBuf::from(format!("2024/{name}")),
            stamp: None,
            taken: None,
            clock: None,
            content: ContentHash::from_bytes([0; 32]),
            bytes: 1,
            place: None,
            caption: None,
        }
    }

    fn outcome(name: &str, result: Result<Copied, CopyError>) -> Outcome {
        Outcome { job: job(name), result }
    }

    fn table(actions: &[Action], outcomes: &[Outcome]) -> Vec<Vec<String>> {
        table_with((actions, &[]), outcomes)
    }

    fn table_with(found: (&[Action], &[Unreadable]), outcomes: &[Outcome]) -> Vec<Vec<String>> {
        let mut bytes = Vec::new();
        write_report(&mut bytes, found, outcomes).expect("write");
        csv::Reader::from_reader(bytes.as_slice())
            .into_records()
            .map(|record| record.expect("row").iter().map(str::to_owned).collect())
            .collect()
    }

    fn row(cells: [&str; 6]) -> Vec<String> {
        cells.map(str::to_owned).to_vec()
    }

    #[test]
    fn a_dry_run_lists_copies_without_results() {
        let rows = table(&[Action::Copy(job("a.jpg"))], &[]);
        assert_eq!(
            rows,
            [row(["Takeout/a.jpg", "copy", "no original in library", "", "2024/a.jpg", ""])]
        );
    }

    #[test]
    fn files_that_could_not_be_read_are_listed_last_with_why() {
        let empty = [Unreadable::new("D:\\Pictures\\e.jpg", &"it is empty")];
        let rows = table_with((&[Action::Copy(job("a.jpg"))], &empty), &[]);
        let last = row(["D:/Pictures/e.jpg", "unreadable", "it is empty", "", "", ""]);
        assert_eq!((rows.len(), rows.last()), (2, Some(&last)));
    }

    #[test]
    fn results_say_what_happened_to_each_copy() {
        let actions = [
            Action::Copy(job("a.jpg")),
            Action::Copy(job("b.jpg")),
            Action::Copy(job("c.jpg")),
            Action::Copy(job("d.jpg")),
        ];
        let outcomes = [
            outcome("a.jpg", Ok(Copied { details_kept: true })),
            outcome("b.jpg", Ok(Copied { details_kept: false })),
            outcome("c.jpg", Err(CopyError::Io(io::Error::other("disk on fire")))),
        ];
        let results: Vec<_> =
            table(&actions, &outcomes).into_iter().map(|r| r[5].clone()).collect();
        assert_eq!(
            results,
            ["copied, details kept beside it", "copied", "failed: disk on fire", "not attempted"]
        );
    }

    fn skip(path: &str, why: SkipReason) -> Action {
        Action::Skip { path: PathBuf::from(path), why }
    }

    fn decide(path: &str, doubt: Doubt, candidates: &[&str]) -> Action {
        let candidates = candidates.iter().map(PathBuf::from).collect();
        Action::Decide { path: path.into(), doubt, candidates }
    }

    #[test]
    fn skips_say_which_original_covers_them() {
        let by = || PathBuf::from("lib\\A.jpg");
        let actions = [
            skip("1", SkipReason::Covered { by: by(), tier: Tier::Exact }),
            skip("2", SkipReason::Covered { by: by(), tier: Tier::Moment }),
            skip("3", SkipReason::Redundant { of: by() }),
            skip("4", SkipReason::KeptOriginal),
        ];
        assert_eq!(
            table(&actions, &[]),
            [
                row(["1", "skip", "original exists (identical bytes)", "lib/A.jpg", "", ""]),
                row(["2", "skip", "original exists (same shot)", "lib/A.jpg", "", ""]),
                row(["3", "skip", "duplicate inside Takeout", "lib/A.jpg", "", ""]),
                row(["4", "skip", "reviewer kept the original", "", "", ""]),
            ]
        );
    }

    fn asked(doubt: Doubt, candidates: &[&str]) -> (String, String) {
        let rows = table(&[decide("q", doubt, candidates)], &[]);
        (rows[0][2].clone(), rows[0][3].clone())
    }

    #[test]
    fn open_questions_name_their_doubt_and_candidates() {
        let row = |why: &str, related: &str| (why.to_owned(), related.to_owned());
        assert_eq!(
            asked(Doubt::Burst, &["lib\\A.jpg", "lib/B.jpg"]),
            row("taken at the same moment as an existing photo", "lib/A.jpg; lib/B.jpg")
        );
        assert_eq!(asked(Doubt::Lookalike, &[]), row("looks like an existing photo", ""));
        assert_eq!(
            asked(Doubt::Richer, &[]),
            row("Takeout copy is higher quality than your original", "")
        );
    }

    #[test]
    fn undecided_rows_are_marked_as_such() {
        assert_eq!(table(&[decide("q", Doubt::Burst, &[])], &[])[0][1], "undecided");
    }
}
