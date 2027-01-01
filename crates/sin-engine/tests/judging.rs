//! Judging Takeout files against the library, quick and deep.
#![expect(clippy::unwrap_used, reason = "a test stops at the first broken expectation")]

use std::fs;

use exif::Tag;
use image::{RgbImage, imageops};
use sin_core::{Doubt, Verdict};
use sin_engine::fixture::{text, with_exif as with_fields};
use sin_engine::{ScanOptions, Thoroughness};
use tempfile::TempDir;

mod google;
mod support;
use support::{
    TAKEN, World, encode, gradient, jpeg, put, roots, run_quick, run_with, same_in_both, with_exif,
    with_orientation, world,
};

/// One picture at any size, taken at [`TAKEN`].
fn shot(width: u32, height: u32) -> Vec<u8> {
    with_exif(&encode(&gradient(width, height)), TAKEN)
}

/// The verdict on the Takeout's `theirs` beside the library's `ours`, by a
/// quick scan and by a deep one.
fn both_verdicts(ours: &[u8], theirs: &[u8]) -> [Verdict; 2] {
    let world = world();
    put(world.library.path(), "2024/A.jpg", ours);
    put(world.takeout.path(), "Photos from 2024/B.jpg", theirs);
    let quick = run_quick(&roots(world.library.path(), world.takeout.path()));
    [quick, deep(&world)].map(|mut found| found.judgements.remove(0).verdict)
}

const fn is_asked(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::Review { doubt: Doubt::Burst, .. })
}

const fn is_same(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::Review { doubt: Doubt::Same, .. })
}

#[test]
fn another_picture_of_the_same_second_is_never_skipped() {
    let other = |width, height| {
        with_exif(&encode(&imageops::flip_horizontal(&gradient(width, height))), TAKEN)
    };
    for theirs in [other(400, 300), other(200, 150), other(1200, 900)] {
        assert!(both_verdicts(&shot(400, 300), &theirs).iter().all(is_asked));
    }
}

#[test]
fn a_picture_that_cannot_be_opened_is_never_skipped() {
    let broken = with_exif(&[0xFF, 0xD8, 0xFF, 0xD9], TAKEN);
    assert!(both_verdicts(&shot(400, 300), &broken).iter().all(is_asked));
    assert!(both_verdicts(&broken, &shot(400, 300)).iter().all(is_asked));
}

#[test]
fn frames_of_a_burst_are_told_apart_however_alike_they_look() {
    let frame = |width, height, fraction| {
        let time = [text(Tag::DateTimeOriginal, TAKEN), text(Tag::SubSecTimeOriginal, fraction)];
        with_fields(&encode(&gradient(width, height)), &time)
    };
    let [quick, deep] = both_verdicts(&frame(400, 300, "12"), &frame(396, 297, "48"));
    assert_eq!(quick, Verdict::Import);
    assert!(matches!(deep, Verdict::Review { doubt: Doubt::Lookalike, .. }), "{deep:?}");
    let same = both_verdicts(&frame(400, 300, "12"), &frame(396, 297, "120"));
    assert!(same.iter().all(is_same), "{same:?}");
}

#[test]
fn a_bigger_takeout_version_of_a_known_shot_is_offered_for_review() {
    let world = world();
    put(world.library.path(), "2024/A.jpg", &shot(400, 300));
    put(world.takeout.path(), "Photos from 2024/A.jpg", &shot(1200, 900));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(matches!(
        &found.judgements[0].verdict,
        Verdict::Review { doubt: Doubt::Richer, candidates } if candidates.len() == 1
    ));
}

#[test]
fn a_smaller_takeout_version_is_no_better_and_still_asked_about() {
    let world = world();
    put(world.library.path(), "2024/A.jpg", &shot(1200, 900));
    put(world.takeout.path(), "Photos from 2024/A.jpg", &shot(400, 300));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(is_same(&found.judgements[0].verdict));
}

fn deep(world: &World) -> sin_engine::Scan {
    run_with(
        &roots(world.library.path(), world.takeout.path()),
        &ScanOptions::new(Thoroughness::Deep),
    )
}

/// Whether a deep scan takes the Takeout's file for a lookalike of the
/// library's picture.
fn looks_alike(library: &RgbImage, takeout: &[u8]) -> bool {
    let world = world();
    put(world.library.path(), "2024/S.jpg", &encode(library));
    put(world.takeout.path(), "Photos from 2024/S.jpg", takeout);
    let verdict = deep(&world).judgements.first().map(|judgement| judgement.verdict.clone());
    matches!(verdict, Some(Verdict::Review { doubt: Doubt::Lookalike, .. }))
}

#[test]
fn a_downscaled_and_recompressed_copy_is_found_as_a_lookalike() {
    let picture = gradient(640, 480);
    let small = imageops::resize(&picture, 160, 120, imageops::FilterType::Triangle);
    assert!(looks_alike(&picture, &encode(&small)), "smaller and recompressed");
}

#[test]
fn a_rotated_copy_is_found_by_honouring_exif_orientation() {
    let upright = gradient(640, 480);
    let sideways = imageops::rotate270(&upright);
    assert!(looks_alike(&upright, &with_orientation(&encode(&sideways), 6)), "turned back");
}

#[test]
fn an_unrelated_picture_is_still_imported_by_a_deep_scan() {
    let world = world();
    put(world.library.path(), "2024/S.jpg", &encode(&gradient(640, 480)));
    let other = imageops::flip_horizontal(&gradient(640, 480));
    put(world.takeout.path(), "Photos from 2024/T.jpg", &encode(&other));
    assert_eq!(deep(&world).judgements[0].verdict, Verdict::Import);
}

/// Two empty folders, and quick scans that keep what they read in a third.
fn cached() -> (World, TempDir, ScanOptions) {
    let cache = TempDir::new().unwrap();
    let options = ScanOptions {
        cache_folder: Some(cache.path().into()),
        ..ScanOptions::new(Thoroughness::Quick)
    };
    (world(), cache, options)
}

#[test]
fn the_scan_cache_is_written_and_reused_but_never_trusted_after_a_change() {
    let (world, cache, options) = cached();
    same_in_both(&world);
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
    let (world, cache, options) = cached();
    put(world.takeout.path(), "Photos from 2024/A.jpg", &jpeg(400, 300, 10));
    let roots = roots(world.library.path(), world.takeout.path());
    drop(run_with(&roots, &options));
    for entry in fs::read_dir(cache.path()).unwrap() {
        fs::write(entry.unwrap().path(), b"garbage").unwrap();
    }
    assert_eq!(run_with(&roots, &options).judgements[0].verdict, Verdict::Import);
}

#[test]
fn a_quick_scan_says_the_same_after_a_deep_one_as_before() {
    let (world, cache) = (world(), TempDir::new().unwrap());
    put(world.library.path(), "2024/S.jpg", &encode(&gradient(400, 300)));
    put(world.takeout.path(), "Photos from 2024/T.jpg", &encode(&gradient(200, 150)));
    let verdict = |depth| {
        let cache_folder = Some(cache.path().into());
        let options = ScanOptions { cache_folder, ..ScanOptions::new(depth) };
        let roots = roots(world.library.path(), world.takeout.path());
        run_with(&roots, &options).judgements.remove(0).verdict
    };
    let depths = [Thoroughness::Quick, Thoroughness::Deep, Thoroughness::Quick, Thoroughness::Deep];
    let [first, looked, second, again] = depths.map(verdict);
    assert_eq!((&first, &second), (&Verdict::Import, &first));
    assert!(matches!(looked, Verdict::Review { doubt: Doubt::Lookalike, .. }));
    assert_eq!(looked, again);
}
