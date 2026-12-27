//! Reading and copying from a Takeout still packed in zips.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;
use std::path::Path;

use sin_core::Verdict;
use sin_engine::{ScanOptions, Thoroughness, read_takeout_file};

mod support;
use support::{
    World, copied, jobs_of, jpeg, landed_on_its_day, original, put, roots, run_quick, run_with,
    sidecar, world, zip_of,
};

fn verdict_of(found: &sin_engine::Scan, name: &str) -> Verdict {
    let judgement = found
        .judgements
        .iter()
        .find(|j| j.takeout.file_name().is_some_and(|n| n == name))
        .unwrap_or_else(|| panic!("no verdict for {name}"));
    judgement.verdict.clone()
}

fn archived() -> World {
    let fixture = world();
    let original = original();
    put(fixture.library.path(), "2024/2024-03-15/A.jpg", &original);
    let json = sidecar(1_710_000_000, "");
    zip_of(
        &fixture.takeout.path().join("takeout-001.zip"),
        &[
            ("Takeout/Google Photos/Photos from 2024/A.jpg", original.as_slice()),
            ("Takeout/Google Photos/Photos from 2024/C.jpg", &jpeg(400, 300, 200)),
            (
                "Takeout/Google Photos/Photos from 2024/C.jpg.supplemental-metadata.json",
                json.as_bytes(),
            ),
            ("__MACOSX/Takeout/junk.jpg", b"junk"),
        ],
    );
    fixture
}

fn files_in(root: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_zipped_takeout_is_judged_without_extracting_anything() {
    let fixture = archived();
    let found = run_quick(&roots(fixture.library.path(), fixture.takeout.path()));
    assert!(matches!(verdict_of(&found, "A.jpg"), Verdict::Covered { .. }));
    assert_eq!(verdict_of(&found, "C.jpg"), Verdict::Import);
    assert_eq!(found.judgements.len(), 2);
    assert_eq!(files_in(fixture.takeout.path()), ["takeout-001.zip"]);
}

#[test]
fn files_are_copied_straight_out_of_the_zip_and_stamped_from_its_sidecar() {
    let fixture = archived();
    let roots = roots(fixture.library.path(), fixture.takeout.path());
    let jobs = jobs_of(run_quick(&roots));
    let outcomes = copied(&roots, &jobs);
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
    landed_on_its_day(fixture.library.path());
    assert_eq!(files_in(fixture.takeout.path()), ["takeout-001.zip"]);
}

#[test]
fn a_sidecar_in_another_part_of_the_export_still_finds_its_photo() {
    let fixture = world();
    let json = sidecar(1_710_000_000, "");
    let folder = "Takeout/Google Photos/Photos from 2024";
    let media = format!("{folder}/C.jpg");
    let sidecar_name = format!("{folder}/C.jpg.supplemental-metadata.json");
    zip_of(&fixture.takeout.path().join("takeout-001.zip"), &[(&media, &jpeg(400, 300, 200))]);
    zip_of(&fixture.takeout.path().join("takeout-002.zip"), &[(&sidecar_name, json.as_bytes())]);
    let found = run_quick(&roots(fixture.library.path(), fixture.takeout.path()));
    assert_eq!(found.takeout[0].taken_utc().map(sin_core::UtcSecond::unix), Some(1_710_000_000));
}

#[test]
fn a_single_zip_file_can_be_the_takeout() {
    let fixture = archived();
    let zip = fixture.takeout.path().join("takeout-001.zip");
    let found = run_quick(&roots(fixture.library.path(), &zip));
    assert_eq!(verdict_of(&found, "C.jpg"), Verdict::Import);
    let roots = roots(fixture.library.path(), &zip);
    let outcomes = copied(&roots, &jobs_of(found));
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
}

#[test]
fn one_file_can_be_read_back_out_of_a_zip_for_preview() {
    let fixture = archived();
    let roots = roots(fixture.library.path(), fixture.takeout.path());
    let found = run_quick(&roots);
    let judged = found.takeout.iter().find(|f| f.path.ends_with("C.jpg")).unwrap();
    let bytes = read_takeout_file(&roots, &judged.path).unwrap();
    assert_eq!(bytes, jpeg(400, 300, 200));
}

#[test]
fn a_broken_zip_is_reported_and_does_not_stop_the_scan() {
    let fixture = archived();
    fs::write(fixture.takeout.path().join("takeout-002.zip"), b"not a zip").unwrap();
    let found = run_quick(&roots(fixture.library.path(), fixture.takeout.path()));
    assert_eq!(found.judgements.len(), 2);
    assert!(found.unreadable.iter().any(|u| u.path.ends_with("takeout-002.zip")));
}

#[test]
fn only_the_zips_asked_for_are_read_and_the_others_stay_known() {
    let (fixture, cache) = (world(), tempfile::TempDir::new().unwrap());
    let (parts, library) = (fixture.takeout.path(), fixture.library.path());
    for (part, shade) in [("1.zip", 1), ("2.zip", 2), ("other.zip", 3)] {
        zip_of(&parts.join(part), &[(&format!("{part}.jpg"), &jpeg(40, 30, shade))]);
    }
    let read = |only: &[&str]| {
        let options = ScanOptions {
            cache_folder: Some(cache.path().into()),
            only: only.iter().map(Into::into).collect(),
            ..ScanOptions::new(Thoroughness::Quick)
        };
        let found = run_with(&roots(library, parts), &options);
        (found.takeout.len(), found.reuse.kept, found.reuse.read)
    };
    assert_eq!(read(&[]), (3, 0, 3));
    assert_eq!(read(&["1.zip", "2.zip"]), (2, 2, 0));
    assert_eq!(read(&[]), (3, 3, 0));
}
