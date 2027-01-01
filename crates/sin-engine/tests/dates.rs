//! Which day each photo and video of a Takeout goes to, and which of them the
//! library may have already, where little says when they were taken.

use std::path::Path;
use std::time::UNIX_EPOCH;

use sin_core::{CopyJob, Dated, Doubt, Verdict};
use sin_engine::{ScanOptions, Thoroughness};
use tempfile::TempDir;

mod support;
use support::{
    World, android_video, copied, encode, gradient, jobs_of, jpeg, put, roots, run_quick, run_with,
    sidecar, world,
};

const YEAR: &str = "Takeout/Google Photos/Photos from 2024";
/// 9 March 2024, 16:00 in universal time.
const TAKEN: i64 = 1_710_000_000;

/// A Takeout with these files in the folder of a year.
fn sent(files: &[(&str, Vec<u8>)]) -> World {
    let world = world();
    for (name, bytes) in files {
        put(world.takeout.path(), &format!("{YEAR}/{name}"), bytes);
    }
    world
}

fn copies(world: &World) -> Vec<CopyJob> {
    jobs_of(run_quick(&roots(world.library.path(), world.takeout.path())))
}

/// Where the file of this name goes, if it is copied.
fn goes(jobs: &[CopyJob], name: &str) -> Option<String> {
    let job = jobs.iter().find(|job| job.from.ends_with(name))?;
    Some(job.to.to_string_lossy().replace('\\', "/"))
}

fn about(taken: i64, extra: &str) -> Vec<u8> {
    sidecar(taken, extra).into_bytes()
}

#[test]
fn a_live_photos_clip_goes_with_its_picture() {
    let world = sent(&[
        ("IMG_1.HEIC", b"a picture".to_vec()),
        ("IMG_1.MP4", b"its clip".to_vec()),
        ("IMG_1.HEIC.supplemental-metadata.json", about(TAKEN, "")),
        ("IMG_1(1).HEIC", b"another picture".to_vec()),
        ("IMG_1(1).MP4", b"the clip of that".to_vec()),
        ("IMG_1.HEIC.supplemental-metadata(1).json", about(TAKEN + 86_400, "")),
        ("PXL_2.MP.jpg", b"a motion photo".to_vec()),
        ("PXL_2.MP", b"the clip in it".to_vec()),
        ("PXL_2.MP.jpg.supplemental-metadata.json", about(TAKEN + 2 * 86_400, "")),
    ]);
    let jobs = copies(&world);
    let goes = |name| goes(&jobs, name).unwrap();
    assert_eq!(goes("IMG_1.MP4"), "2024/2024-03-09/IMG_1.MP4");
    assert_eq!(goes("IMG_1(1).MP4"), "2024/2024-03-10/IMG_1(1).MP4");
    assert_eq!(goes("PXL_2.MP"), "2024/2024-03-11/PXL_2.MP.mp4");
}

#[test]
fn what_is_said_of_a_picture_is_said_of_its_clip_and_noted_once() {
    let json = about(TAKEN, r#","favorited":true,"trashed":true"#);
    let world = sent(&[
        ("IMG_1.JPG", jpeg(40, 30, 1)),
        ("IMG_1.MP4", b"its clip".to_vec()),
        ("IMG_1.JPG.supplemental-metadata.json", json),
    ]);
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(found.takeout.iter().all(sin_core::Facts::is_trashed), "both are in the bin");
    let brought = &found.keepsakes.brought;
    let favourites: Vec<_> = brought.iter().filter(|(_, extras)| extras.favorite).collect();
    assert!(matches!(&favourites[..], [(photo, _)] if photo.ends_with("IMG_1.JPG")));
}

#[test]
fn a_video_made_at_another_time_is_no_clip_of_the_picture() {
    let clip = |name: &'static str, taken| {
        let world = sent(&[
            ("IMG_1.JPG.supplemental-metadata.json", about(TAKEN, "")),
            (name, android_video(taken)),
        ]);
        run_quick(&roots(world.library.path(), world.takeout.path())).takeout.remove(0).google
    };
    assert!(clip("IMG_1.mp4", TAKEN + 60).is_some() && clip("IMG_1.mp4", TAKEN - 60).is_some());
    assert!(clip("IMG_1.mp4", TAKEN + 61).is_none());
    assert!(clip("IMG_10.mp4", TAKEN).is_none(), "of another name");
}

#[test]
fn a_photo_of_the_same_name_is_no_clip() {
    let world = sent(&[
        ("IMG_1.JPG.supplemental-metadata.json", about(TAKEN, "")),
        ("IMG_1.png", b"a screenshot".to_vec()),
    ]);
    assert_eq!(goes(&copies(&world), "IMG_1.png").as_deref(), Some("Undated/IMG_1.png"));
}

#[test]
fn an_edited_version_in_another_language_has_the_originals_date() {
    let marks = ["edited", "bearbeitet", "modifi\u{e9}", "modifie\u{301}", "ha editado"];
    let names = marks.map(|mark| format!("a-{mark}.jpg"));
    let mut files = vec![("a.jpg.supplemental-metadata.json", about(TAKEN, ""))];
    files.extend(names.iter().zip(1..).map(|(name, shade)| (name.as_str(), jpeg(40, 30, shade))));
    let jobs = copies(&sent(&files));
    for name in &names {
        assert_eq!(goes(&jobs, name), Some(format!("2024/2024-03-09/{name}")));
    }
}

#[test]
fn a_photo_that_only_its_name_dates_is_kept_under_that_day() {
    let world = sent(&[
        ("IMG-20240316-WA0001.jpg", jpeg(40, 30, 1)),
        ("Screenshot_20240317-101112.png", b"a screenshot".to_vec()),
        ("mystery.jpg", jpeg(40, 30, 3)),
    ]);
    let cache = TempDir::new().unwrap();
    let cache_folder = Some(cache.path().into());
    let options = ScanOptions { cache_folder, ..ScanOptions::new(Thoroughness::Quick) };
    let roots = roots(world.library.path(), world.takeout.path());
    let first = run_with(&roots, &options);
    assert_eq!(first.takeout, run_with(&roots, &options).takeout, "the same from what was kept");
    assert!(first.takeout.iter().take(2).all(|facts| facts.dated() == Dated::Name));
    let jobs = jobs_of(first);
    let shown = "2024/2024-03-17/Screenshot_20240317-101112.png";
    assert_eq!(goes(&jobs, "Screenshot_20240317-101112.png").as_deref(), Some(shown));
    let day = "2024/2024-03-16/IMG-20240316-WA0001.jpg";
    assert_eq!(goes(&jobs, "IMG-20240316-WA0001.jpg").as_deref(), Some(day));
    assert_eq!(goes(&jobs, "mystery.jpg").as_deref(), Some("Undated/mystery.jpg"));
    assert!(copied(&roots, &jobs).iter().all(|outcome| outcome.result.is_ok()));
    let changed = world.library.path().join(shown).metadata().unwrap().modified().unwrap();
    let named = jobs.iter().find(|job| job.to == Path::new(shown)).unwrap().taken.unwrap();
    let since = i64::try_from(changed.duration_since(UNIX_EPOCH).unwrap().as_secs()).unwrap();
    assert_eq!(since, named.unix(), "the copy is dated so too");
}

#[test]
fn a_photo_goes_in_the_folder_its_day_has() {
    let world = sent(&[("a.jpg", jpeg(40, 30, 1)), ("a.jpg.json", about(TAKEN, ""))]);
    put(world.library.path(), "2024/2024-03-09 Rome/x.jpg", &jpeg(40, 30, 9));
    let to = goes(&copies(&world), "a.jpg");
    assert_eq!(to.as_deref(), Some("2024/2024-03-09 Rome/a.jpg"));
}

/// What a quick scan says of this photo when the library holds that one
/// larger, neither saying when it was taken.
fn smaller(ours: &str, theirs: &str) -> Option<Verdict> {
    let world = world();
    put(world.library.path(), ours, &encode(&gradient(400, 300)));
    put(world.takeout.path(), theirs, &encode(&gradient(200, 150)));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    Some(found.judgements.first()?.verdict.clone())
}

#[test]
fn a_photo_without_a_time_is_held_against_the_one_of_its_name() {
    let (ours, theirs) = ("2024/IMG-WA0001.JPG", "Photos from 2024/IMG-WA0001.jpg");
    let doubted = Verdict::Review { doubt: Doubt::Lookalike, candidates: vec![ours.into()] };
    assert_eq!(smaller(ours, theirs), Some(doubted));
    assert_eq!(smaller(ours, "Photos from 2024/IMG-WA0002.jpg"), Some(Verdict::Import));
}

#[test]
fn a_photo_that_shows_something_else_is_new_whatever_its_name() {
    let world = world();
    put(world.library.path(), "2024/scan.jpg", &encode(&gradient(400, 300)));
    let turned = image::imageops::rotate180(&gradient(400, 300));
    put(world.takeout.path(), "Photos from 2024/scan.jpg", &encode(&turned));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert_eq!(found.judgements[0].verdict, Verdict::Import);
    assert!(found.takeout[0].visual.is_some(), "it was looked at");
}
