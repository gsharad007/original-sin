//! A scan, the copies after it and a second scan, end to end.

use std::fs;

use sin_core::{Action, Decisions, Layout, Plan, Verdict};
use sin_engine::{
    Cancel, Cancelled, Rewritten, ScanOptions, Thoroughness, absolve, choose_roots, scan,
    write_report,
};
use tempfile::TempDir;

#[cfg(test)]
mod collection;
mod support;
use support::{
    NOTHING, TAKEN, World, copied, jobs_of, jpeg, landed_on_its_day, original, put, quiet, roots,
    run_quick, with_exif, world,
};

fn fixture() -> World {
    let fixture = world();
    let original = original();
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

fn run(fixture: &World) -> sin_engine::Scan {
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
    let outcomes = copied(&roots, &jobs);
    assert!(outcomes.iter().all(|o| o.result.is_ok()));
    landed_on_its_day(fixture.library.path());
    assert!(fixture.takeout.path().join("Takeout/Photos from 2024/C.jpg").exists());
}

#[test]
fn second_scan_after_absolution_imports_nothing() {
    let fixture = fixture();
    let first = run(&fixture);
    let jobs = jobs_of(first);
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    drop(copied(&roots, &jobs));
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
    let outcomes = copied(&roots, &[job.clone()]);
    assert!(outcomes[0].result.is_err());
    assert_eq!(fs::read(fixture.library.path().join(&job.to)).unwrap(), before);
}

#[test]
fn a_cancelled_import_copies_nothing_more() {
    let fixture = fixture();
    let jobs = jobs_of(run(&fixture));
    let roots = choose_roots(fixture.library.path(), fixture.takeout.path()).unwrap();
    let cancel = Cancel::default();
    cancel.request();
    let outcomes = absolve(&roots, (&jobs, &Rewritten::default(), NOTHING), &cancel, &quiet);
    assert!(!jobs.is_empty() && outcomes.is_empty(), "{outcomes:?}");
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
    let plan = Plan::new(&found.library, &found.takeout, found.judgements.clone(), Layout::YearDay);
    let mut out = Vec::new();
    write_report(&mut out, (&found, &plan.actions(&Decisions::new())), None).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.lines().count(), 4);
    assert!(text.contains("copy") && text.contains("original exists (identical bytes)"));
}

#[test]
fn a_photo_an_earlier_version_wrote_into_is_copied_into_another_library() {
    let (world, cache) = (world(), TempDir::new().unwrap());
    let now = jpeg(120, 90, 7);
    put(world.takeout.path(), "A.jpg", &now);
    let first = sin_engine::hash_of(b"as it was");
    let kept = format!("{}\t{first}\n", sin_engine::hash_of(&now));
    fs::write(cache.path().join("rewritten.tsv"), kept).unwrap();
    let roots = roots(world.library.path(), world.takeout.path());
    let options = ScanOptions {
        cache_folder: Some(cache.path().into()),
        ..ScanOptions::new(Thoroughness::Quick)
    };
    let jobs = jobs_of(support::run_with(&roots, &options));
    assert_eq!(jobs[0].content, first, "known by its first hash");
    let known = Rewritten::load(cache.path());
    let copied = absolve(&roots, (&jobs, &known, NOTHING), &Cancel::default(), &quiet);
    assert!(copied[0].result.is_ok(), "{copied:?}");
    assert_eq!(fs::read(world.library.path().join(&jobs[0].to)).unwrap(), now);
}
