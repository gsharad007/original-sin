//! Reading and copying from a Takeout still packed in zips.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;
use std::path::Path;

use sin_core::Verdict;
use sin_engine::{Cancel, absolve, read_takeout_file};
use tempfile::TempDir;

mod support;
use support::{TAKEN, jobs_of, jpeg, put, quiet, roots, run_quick, sidecar, with_exif, zip_of};

fn verdict_of(found: &sin_engine::Scan, name: &str) -> Verdict {
    let judgement = found
        .judgements
        .iter()
        .find(|j| j.takeout.file_name().is_some_and(|n| n == name))
        .unwrap_or_else(|| panic!("no verdict for {name}"));
    judgement.verdict.clone()
}

struct Archived {
    library: TempDir,
    takeout: TempDir,
}

fn archived() -> Archived {
    let fixture = Archived { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() };
    let original = with_exif(&jpeg(400, 300, 10), TAKEN);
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
    let outcomes = absolve(&roots, &jobs, &Cancel::default(), &quiet);
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
    let landed = fixture.library.path().join("2024/2024-03-09/C.jpg");
    let mtime = landed.metadata().unwrap().modified().unwrap();
    assert_eq!(mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_710_000_000);
    assert_eq!(files_in(fixture.takeout.path()), ["takeout-001.zip"]);
}

#[test]
fn a_sidecar_in_another_part_of_the_export_still_finds_its_photo() {
    let fixture = Archived { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() };
    let json = sidecar(1_710_000_000, "");
    let folder = "Takeout/Google Photos/Photos from 2024";
    let media = format!("{folder}/C.jpg");
    let sidecar_name = format!("{folder}/C.jpg.supplemental-metadata.json");
    zip_of(&fixture.takeout.path().join("takeout-001.zip"), &[(&media, &jpeg(400, 300, 200))]);
    zip_of(&fixture.takeout.path().join("takeout-002.zip"), &[(&sidecar_name, json.as_bytes())]);
    let found = run_quick(&roots(fixture.library.path(), fixture.takeout.path()));
    assert_eq!(found.takeout[0].utc.map(sin_core::UtcSecond::unix), Some(1_710_000_000));
}

#[test]
fn a_single_zip_file_can_be_the_takeout() {
    let fixture = archived();
    let zip = fixture.takeout.path().join("takeout-001.zip");
    let found = run_quick(&roots(fixture.library.path(), &zip));
    assert_eq!(verdict_of(&found, "C.jpg"), Verdict::Import);
    let roots = roots(fixture.library.path(), &zip);
    let outcomes = absolve(&roots, &jobs_of(found), &Cancel::default(), &quiet);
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
