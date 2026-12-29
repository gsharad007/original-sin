use std::io;

use sin_core::ContentHash;

use super::*;
use crate::absolve::{Copied, CopyError};

mod judged;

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

/// What became of each file, without what it was judged by.
fn table(actions: &[Action], outcomes: Option<&[Outcome]>) -> Vec<Vec<String>> {
    let rows = table_with((&Scan::default(), actions), outcomes).into_iter();
    rows.map(|row| row[..6].to_vec()).collect()
}

fn table_with(found: (&Scan, &[Action]), outcomes: Option<&[Outcome]>) -> Vec<Vec<String>> {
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
    let rows = table(&[Action::Copy(job("a.jpg"))], None);
    assert_eq!(
        rows,
        [row(["Takeout/a.jpg", "copy", "no original in library", "", "2024/a.jpg", ""])]
    );
}

#[test]
fn files_that_could_not_be_read_are_listed_last_with_why() {
    let empty = [Unreadable::new("D:\\Pictures\\e.jpg", &"it is empty")];
    let scan = Scan { unreadable: empty.to_vec(), ..Scan::default() };
    let rows = table_with((&scan, &[Action::Copy(job("a.jpg"))]), None);
    let last = row(["D:/Pictures/e.jpg", "unreadable", "it is empty", "", "", ""]);
    assert_eq!((rows.len(), &rows[1][..6]), (2, &last[..]));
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
        table(&actions, Some(&outcomes)).into_iter().map(|r| r[5].clone()).collect();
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
fn a_clip_within_a_photo_is_not_called_identical_to_it() {
    let photo = || PathBuf::from("A.MP.jpg");
    let actions = [
        skip("A.MP", SkipReason::Covered { by: photo() }),
        skip("A.mp4", SkipReason::Redundant { of: photo() }),
    ];
    let said = table(&actions, None).into_iter().map(|row| row[2].clone());
    assert_eq!(
        said.collect::<Vec<_>>(),
        ["clip held by an existing motion photo", "clip held by a motion photo in the Takeout"]
    );
}

#[test]
fn skips_say_which_original_covers_them() {
    let by = || PathBuf::from("lib\\A.jpg");
    let actions = [
        skip("1", SkipReason::Covered { by: by() }),
        skip("3", SkipReason::Redundant { of: by() }),
        skip("4", SkipReason::KeptOriginal),
    ];
    assert_eq!(
        table(&actions, None),
        [
            row(["1", "skip", "original exists (identical bytes)", "lib/A.jpg", "", ""]),
            row(["3", "skip", "duplicate inside Takeout", "lib/A.jpg", "", ""]),
            row(["4", "skip", "reviewer kept the original", "", "", ""]),
        ]
    );
}

fn asked(doubt: Doubt, candidates: &[&str]) -> (String, String) {
    let rows = table(&[decide("q", doubt, candidates)], None);
    (rows[0][2].clone(), rows[0][3].clone())
}

#[test]
fn open_questions_name_their_doubt_and_candidates() {
    let row = |why: &str, related: &str| (why.to_owned(), related.to_owned());
    assert_eq!(
        asked(Doubt::Burst, &["lib\\A.jpg", "lib/B.jpg"]),
        row("taken at the same moment as an existing photo", "lib/A.jpg; lib/B.jpg")
    );
    assert_eq!(
        asked(Doubt::Same, &["lib/A.jpg"]),
        row("same shot as an existing photo, but not the same file", "lib/A.jpg")
    );
    assert_eq!(asked(Doubt::BinnedHere, &[]).0, "the library holds it only in a phone's bin");
    assert_eq!(asked(Doubt::BinnedThere, &[]).0, "it is in the bin of Google Photos");
    assert_eq!(asked(Doubt::Lookalike, &[]), row("looks like an existing photo", ""));
    assert_eq!(
        asked(Doubt::Richer, &[]),
        row("Takeout copy is higher quality than your original", "")
    );
}

#[test]
fn undecided_rows_are_marked_as_such() {
    assert_eq!(table(&[decide("q", Doubt::Burst, &[])], None)[0][1], "undecided");
}

#[test]
fn a_copy_stopped_before_the_first_is_told_from_one_never_asked_for() {
    let actions = [Action::Copy(job("a.jpg"))];
    let result = |outcomes| table(&actions, outcomes)[0][5].clone();
    assert_eq!((result(None).as_str(), result(Some(&[])).as_str()), ("", "not attempted"));
}
