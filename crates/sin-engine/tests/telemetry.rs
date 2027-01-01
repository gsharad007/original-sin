//! The progress a scan and a copy report.
#![expect(clippy::unwrap_used, reason = "a test stops at the first broken expectation")]

use std::collections::BTreeSet;
use std::fs;
use std::sync::Mutex;

use sin_cast::SaturatingFrom;
use sin_engine::{
    Cancel, Phase, Progress, Rewritten, ScanOptions, Thoroughness, absolve, choose_roots, scan,
};
use tempfile::TempDir;

mod support;
use support::{
    NOTHING, TAKEN, World, encode, gradient, jobs_of, jpeg, put, quiet, roots, run_quick,
    same_in_both, with_exif, world,
};

fn seen(log: &Mutex<Vec<Progress>>, phase: Phase) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let log = log.lock().unwrap();
    let of = |pick: fn(&Progress) -> usize| {
        log.iter().filter(|p| p.phase == phase).map(pick).collect::<BTreeSet<_>>()
    };
    (of(|p| p.done), of(|p| p.total))
}

fn scan_logged(world: &World, depth: Thoroughness) -> (sin_engine::Scan, Mutex<Vec<Progress>>) {
    let log = Mutex::new(Vec::new());
    let found = scan(
        &roots(world.library.path(), world.takeout.path()),
        &ScanOptions::new(depth),
        &Cancel::default(),
        &|progress| log.lock().unwrap().push(progress),
    )
    .unwrap();
    (found, log)
}

#[test]
fn reading_counts_up_from_one_to_the_number_of_files() {
    let world = world();
    for name in ["a", "b", "c"] {
        put(world.library.path(), &format!("{name}.jpg"), &jpeg(40, 30, name.as_bytes()[0]));
    }
    for name in ["x", "y"] {
        put(world.takeout.path(), &format!("{name}.jpg"), &jpeg(50, 30, name.as_bytes()[0]));
    }
    let (_, log) = scan_logged(&world, Thoroughness::Quick);
    assert_eq!(seen(&log, Phase::ReadingLibrary), ((1..=3).collect(), BTreeSet::from([3])));
    assert_eq!(seen(&log, Phase::ReadingTakeout), ((1..=2).collect(), BTreeSet::from([2])));
}

#[test]
fn looking_counts_up_to_the_photos_that_were_examined() {
    let world = world();
    put(world.library.path(), "L.jpg", &encode(&gradient(200, 150)));
    put(world.takeout.path(), "T.jpg", &encode(&gradient(120, 100)));
    put(world.takeout.path(), "U.jpg", &encode(&gradient(90, 200)));
    let (found, log) = scan_logged(&world, Thoroughness::Deep);
    assert!(found.library[0].visual.is_some(), "looked at when it was read");
    assert_eq!(seen(&log, Phase::Looking), ((1..=2).collect(), BTreeSet::from([2])));
}

#[test]
fn copying_counts_up_from_one() {
    let world = world();
    put(world.takeout.path(), "a.jpg", &jpeg(40, 30, 1));
    put(world.takeout.path(), "b.jpg", &jpeg(50, 30, 2));
    let roots = roots(world.library.path(), world.takeout.path());
    let log = Mutex::new(Vec::new());
    let jobs = jobs_of(run_quick(&roots));
    let tell = |progress| log.lock().unwrap().push(progress);
    let outcomes =
        absolve(&roots, (&jobs, &Rewritten::default(), NOTHING), &Cancel::default(), &tell);
    assert_eq!(outcomes.len(), 2);
    assert_eq!(seen(&log, Phase::Copying), ((1..=2).collect(), BTreeSet::from([2])));
}

#[test]
fn deep_mode_only_looks_at_takeout_photos_that_are_still_undecided() {
    let world = world();
    same_in_both(&world);
    put(world.takeout.path(), "Photos from 2024/N.jpg", &encode(&gradient(300, 200)));
    let (found, _) = scan_logged(&world, Thoroughness::Deep);
    let visual_of = |name: &str| {
        found.takeout.iter().find(|f| f.path.ends_with(name)).expect("listed").visual.is_some()
    };
    assert!(!visual_of("A.jpg"));
    assert!(visual_of("N.jpg"));
    assert!(found.library.iter().all(|f| f.visual.is_some()));
}

#[test]
fn folders_named_like_media_or_archives_are_not_files() {
    let world = world();
    fs::create_dir_all(world.takeout.path().join("album.jpg")).unwrap();
    fs::create_dir_all(world.takeout.path().join("bundle.zip")).unwrap();
    fs::create_dir_all(world.library.path().join("holiday.png")).unwrap();
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(found.takeout.is_empty() && found.library.is_empty());
    assert!(found.unreadable.is_empty(), "{:?}", found.unreadable);
}

#[test]
fn a_scan_reports_size_time_and_camera_of_each_photo() {
    let world = world();
    let bytes = with_exif(&jpeg(400, 300, 10), TAKEN);
    put(world.library.path(), "A.jpg", &bytes);
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    let facts = &found.library[0];
    assert_eq!(facts.bytes, u64::saturating_from(bytes.len()));
    assert_eq!(facts.camera.as_ref().map(sin_core::Camera::as_str), Some("testcam"));
    assert_eq!(facts.local.map(sin_core::LocalSecond::unix), Some(1_710_498_030));
    assert_eq!(facts.shape.map(|s| (s.width(), s.height())), Some((400, 300)));
}

#[test]
fn a_second_scan_through_the_cache_matches_the_first() {
    let world = world();
    let cache = TempDir::new().unwrap();
    put(world.library.path(), "A.jpg", &with_exif(&jpeg(400, 300, 10), TAKEN));
    put(world.takeout.path(), "B.jpg", &encode(&gradient(200, 100)));
    let options = ScanOptions {
        cache_folder: Some(cache.path().into()),
        ..ScanOptions::new(Thoroughness::Deep)
    };
    let roots = choose_roots(world.library.path(), world.takeout.path()).unwrap();
    let first = scan(&roots, &options, &Cancel::default(), &quiet).unwrap();
    let second = scan(&roots, &options, &Cancel::default(), &quiet).unwrap();
    let key = |s: &sin_engine::Scan| {
        s.library
            .iter()
            .chain(&s.takeout)
            .map(|f| {
                (
                    f.path.clone(),
                    f.content,
                    f.bytes,
                    (f.local, f.fraction),
                    f.shape,
                    f.camera.clone(),
                    f.visual,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(key(&first), key(&second));
    assert!(fs::read_dir(cache.path()).unwrap().count() >= 2);
}
