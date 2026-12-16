//! Judging Takeout files against the library, quick and deep.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test stops at the first broken expectation"
)]

use std::fs;

use image::imageops;
use sin_core::{Doubt, Verdict};
use sin_engine::{ScanOptions, Thoroughness};
use tempfile::TempDir;

mod support;
use support::{
    TAKEN, encode, gradient, jpeg, put, roots, run_quick, run_with, with_exif, with_orientation,
};

struct World {
    library: TempDir,
    takeout: TempDir,
}

fn world() -> World {
    World { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() }
}

#[test]
fn a_bigger_takeout_version_of_a_known_shot_is_offered_for_review() {
    let world = world();
    put(world.library.path(), "2024/A.jpg", &with_exif(&jpeg(400, 300, 10), TAKEN));
    put(world.takeout.path(), "Photos from 2024/A.jpg", &with_exif(&jpeg(1200, 900, 10), TAKEN));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(matches!(
        &found.judgements[0].verdict,
        Verdict::Review { doubt: Doubt::Richer, candidates } if candidates.len() == 1
    ));
}

#[test]
fn a_smaller_takeout_version_is_simply_covered() {
    let world = world();
    put(world.library.path(), "2024/A.jpg", &with_exif(&jpeg(1200, 900, 10), TAKEN));
    put(world.takeout.path(), "Photos from 2024/A.jpg", &with_exif(&jpeg(400, 300, 10), TAKEN));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(matches!(found.judgements[0].verdict, Verdict::Covered { .. }));
}

fn deep(world: &World) -> sin_engine::Scan {
    run_with(
        &roots(world.library.path(), world.takeout.path()),
        &ScanOptions::new(Thoroughness::Deep),
    )
}

#[test]
fn a_downscaled_and_recompressed_copy_is_found_as_a_lookalike() {
    let world = world();
    let picture = gradient(640, 480);
    put(world.library.path(), "2024/S.jpg", &encode(&picture));
    let small = imageops::resize(&picture, 160, 120, imageops::FilterType::Triangle);
    put(world.takeout.path(), "Photos from 2024/S.jpg", &encode(&small));
    let found = deep(&world);
    assert!(matches!(found.judgements[0].verdict, Verdict::Review { doubt: Doubt::Lookalike, .. }));
}

#[test]
fn a_rotated_copy_is_found_by_honouring_exif_orientation() {
    let world = world();
    let upright = gradient(640, 480);
    put(world.library.path(), "2024/S.jpg", &encode(&upright));
    let sideways = imageops::rotate270(&upright);
    put(world.takeout.path(), "Photos from 2024/S.jpg", &with_orientation(&encode(&sideways), 6));
    let found = deep(&world);
    assert!(matches!(found.judgements[0].verdict, Verdict::Review { doubt: Doubt::Lookalike, .. }));
}

#[test]
fn an_unrelated_picture_is_still_imported_by_a_deep_scan() {
    let world = world();
    put(world.library.path(), "2024/S.jpg", &encode(&gradient(640, 480)));
    let other = imageops::flip_horizontal(&gradient(640, 480));
    put(world.takeout.path(), "Photos from 2024/T.jpg", &encode(&other));
    assert_eq!(deep(&world).judgements[0].verdict, Verdict::Import);
}

#[test]
fn the_scan_cache_is_written_and_reused_but_never_trusted_after_a_change() {
    let world = world();
    let cache = TempDir::new().unwrap();
    let options =
        ScanOptions { depth: Thoroughness::Quick, cache_folder: Some(cache.path().to_path_buf()) };
    let original = with_exif(&jpeg(400, 300, 10), TAKEN);
    put(world.library.path(), "2024/A.jpg", &original);
    put(world.takeout.path(), "Photos from 2024/A.jpg", &original);
    let roots = roots(world.library.path(), world.takeout.path());
    let first = run_with(&roots, &options);
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 2);
    let second = run_with(&roots, &options);
    assert_eq!(first.takeout[0].content, second.takeout[0].content);
    assert_eq!(first.library[0].shape, second.library[0].shape);
    put(world.takeout.path(), "Photos from 2024/A.jpg", &jpeg(300, 200, 99));
    let third = run_with(&roots, &options);
    assert_ne!(first.takeout[0].content, third.takeout[0].content);
}

#[test]
fn a_corrupt_cache_file_is_ignored() {
    let world = world();
    let cache = TempDir::new().unwrap();
    let options =
        ScanOptions { depth: Thoroughness::Quick, cache_folder: Some(cache.path().to_path_buf()) };
    put(world.takeout.path(), "Photos from 2024/A.jpg", &jpeg(400, 300, 10));
    let roots = roots(world.library.path(), world.takeout.path());
    drop(run_with(&roots, &options));
    for entry in fs::read_dir(cache.path()).unwrap() {
        fs::write(entry.unwrap().path(), b"garbage").unwrap();
    }
    assert_eq!(run_with(&roots, &options).judgements[0].verdict, Verdict::Import);
}
