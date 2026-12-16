//! A scan, the copies after it and a second scan, end to end.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;

use sin_core::{Action, Decisions, Layout, Plan, Verdict};
use sin_engine::{
    Cancel, Cancelled, ScanOptions, Thoroughness, absolve, choose_roots, scan, write_report,
};
use tempfile::TempDir;

mod support;
use support::{TAKEN, jobs_of, jpeg, put, quiet, roots, run_quick, with_exif};

struct Fixture {
    library: TempDir,
    takeout: TempDir,
}

fn fixture() -> Fixture {
    let fixture = Fixture { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() };
    let original = with_exif(&jpeg(400, 300, 10), TAKEN);
    put(fixture.library.path(), "2024/2024-03-15/A.jpg", &original);
    put(fixture.takeout.path(), "Takeout/Photos from 2024/A.jpg", &original);
    put(
        fixture.takeout.path(),
        "Takeout/Photos from 2024/A-copy.jpg",
        &with_exif(&jpeg(200, 150, 99), TAKEN),
    );
    put(fixture.takeout.path(), "Takeout/Photos from 2024/C.jpg", &jpeg(400, 300, 200));
    put(
        fixture.takeout.path(),
        "Takeout/Photos from 2024/C.jpg.supplemental-metadata.json",
        br#"{"title":"C.jpg","photoTakenTime":{"timestamp":"1710000000","formatted":"x"}}"#,
    );
    fixture
}

fn run(fixture: &Fixture) -> sin_engine::Scan {
    run_quick(&roots(fixture.library.path(), fixture.takeout.path()))
}

#[test]
fn scan_judges_exact_moment_and_new_photos() {
    let found = run(&fixture());
    let verdicts: Vec<_> = found
        .judgements
        .iter()
        .map(|j| {
            (
                j.takeout.file_name().unwrap().to_string_lossy().into_owned(),
                matches!(j.verdict, Verdict::Import),
            )
        })
        .collect();
    assert_eq!(
        verdicts,
        [("A-copy.jpg".into(), false), ("A.jpg".into(), false), ("C.jpg".into(), true)]
    );
}

#[test]
fn absolution_copies_verified_files_stamped_from_the_sidecar() {
    let fixture = fixture();
    let found = run(&fixture);
    let jobs = jobs_of(found);
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    let outcomes = absolve(&roots, &jobs, &Cancel::default(), &quiet);
    assert!(outcomes.iter().all(|o| o.result.is_ok()));
    let landed = fixture.library.path().join("2024/2024-03-09/C.jpg");
    let mtime = landed.metadata().unwrap().modified().unwrap();
    assert_eq!(mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_710_000_000);
    assert!(fixture.takeout.path().join("Takeout/Photos from 2024/C.jpg").exists());
}

#[test]
fn second_scan_after_absolution_imports_nothing() {
    let fixture = fixture();
    let first = run(&fixture);
    let jobs = jobs_of(first);
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    drop(absolve(&roots, &jobs, &Cancel::default(), &quiet));
    let again = run(&fixture);
    assert!(again.judgements.iter().all(|j| j.verdict != Verdict::Import));
}

#[test]
fn absolution_never_overwrites_an_existing_file() {
    let fixture = fixture();
    let found = run(&fixture);
    let plan = Plan::new(&found.library, &found.takeout, found.judgements, Layout::YearDay);
    let Some(Action::Copy(mut job)) =
        plan.actions(&Decisions::new()).into_iter().find(|a| matches!(a, Action::Copy(_)))
    else {
        panic!("a copy is planned");
    };
    job.to = "2024/2024-03-15/A.jpg".into();
    let before = fs::read(fixture.library.path().join(&job.to)).unwrap();
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    let outcomes = absolve(&roots, &[job.clone()], &Cancel::default(), &quiet);
    assert!(outcomes[0].result.is_err());
    assert_eq!(fs::read(fixture.library.path().join(&job.to)).unwrap(), before);
}

#[test]
fn a_cancelled_scan_stops() {
    let fixture = fixture();
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    let cancel = Cancel::default();
    cancel.request();
    assert_eq!(
        scan(&roots, &ScanOptions::new(Thoroughness::Quick), &cancel, &quiet).unwrap_err(),
        Cancelled
    );
}

#[test]
fn nested_roots_are_refused() {
    let library = TempDir::new().unwrap();
    let inner = library.path().join("takeout");
    fs::create_dir(&inner).unwrap();
    assert!(choose_roots(library.path(), &inner).is_err());
}

#[test]
fn report_lists_every_action_as_csv() {
    let fixture = fixture();
    let found = run(&fixture);
    let plan = Plan::new(&found.library, &found.takeout, found.judgements, Layout::YearDay);
    let mut out = Vec::new();
    write_report(&mut out, &plan.actions(&Decisions::new()), &[]).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.lines().count(), 4);
    assert!(text.contains("copy") && text.contains("original exists (identical bytes)"));
}
