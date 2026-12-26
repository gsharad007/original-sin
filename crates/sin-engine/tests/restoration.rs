//! Copies of a Takeout's files are the files byte for byte; what the
//! Takeout says of them is handed on to be kept beside them.

use std::cell::RefCell;
use std::fs;
use std::io;

use sin_core::{CopyJob, Facts, Roots, UtcSecond, Verdict};
use sin_engine::fixture::{with_app1, with_empty_exif};
use sin_engine::{
    Cancel, CopyError, Keep, Outcome, Rewritten, ScanOptions, Thoroughness, absolve, scan,
};

mod support;
use support::{
    NOTHING, TAKEN, World, android_video, jobs_of, jpeg, put, quiet, roots, run_quick, sidecar,
    with_exif,
};

const GEO: &str = r#","geoData":{"latitude":48.8584,"longitude":-2.2945,"altitude":35.5},"description":"  Tower  ""#;
/// Where a photo taken when the sidecar says goes.
const LANDED: &str = "2024/2024-03-09/C.jpg";

/// A Takeout holding `media` as `C.jpg`, with this sidecar.
fn world(takeout: (&[u8], &[u8])) -> World {
    world_of("C.jpg", takeout)
}

fn world_of(name: &str, (media, json): (&[u8], &[u8])) -> World {
    let world = support::world();
    let file = format!("Takeout/Photos from 2024/{name}");
    put(world.takeout.path(), &file, media);
    put(world.takeout.path(), &format!("{file}.supplemental-metadata.json"), json);
    world
}

/// The Takeout holding `media` as `C.jpg`, with a sidecar, copied into the
/// library: the folders, their roots and how each copy went.
fn copied(media: &[u8], keep: Keep<'_>) -> (World, Roots, Vec<Outcome>) {
    copied_with((media, sidecar(1_710_000_000, GEO).as_bytes()), keep)
}

/// The same, with this sidecar.
fn copied_with(takeout: (&[u8], &[u8]), keep: Keep<'_>) -> (World, Roots, Vec<Outcome>) {
    copied_from(world(takeout), keep)
}

fn copied_from(world: World, keep: Keep<'_>) -> (World, Roots, Vec<Outcome>) {
    let roots = roots(world.library.path(), world.takeout.path());
    let jobs = jobs_of(run_quick(&roots));
    let outcomes =
        absolve(&roots, (&jobs, &Rewritten::default(), keep), &Cancel::default(), &quiet);
    (world, roots, outcomes)
}

#[test]
fn every_copy_is_the_file_byte_for_byte_whatever_it_lacks() {
    let plain = jpeg(120, 90, 77);
    let hollow = with_empty_exif(&plain);
    let damaged = with_app1(&plain, b"Exif\0\0not a tiff header at all");
    for photo in [plain, hollow, damaged] {
        let (world, _, outcomes) = copied(&photo, &|_, _| Ok(true));
        assert!(outcomes[0].result.as_ref().is_ok_and(|done| done.details_kept));
        assert_eq!(fs::read(world.library.path().join(LANDED)).unwrap(), photo);
    }
}

/// A photo that the Takeout tells of, and the copy to make of it.
fn told() -> (World, Roots, Vec<CopyJob>) {
    let world = world((&jpeg(120, 90, 77), sidecar(1_710_000_000, GEO).as_bytes()));
    let roots = roots(world.library.path(), world.takeout.path());
    let jobs = jobs_of(run_quick(&roots));
    (world, roots, jobs)
}

#[test]
fn only_a_file_the_takeout_says_something_of_has_details_to_keep() {
    let kept = |[taken, place, caption]: [bool; 3]| {
        let (_world, roots, mut jobs) = told();
        for job in &mut jobs {
            job.taken = job.taken.filter(|_| taken);
            job.place = job.place.filter(|_| place);
            job.caption = job.caption.take().filter(|_| caption);
        }
        let how: (&[CopyJob], _, Keep<'_>) = (&jobs, &Rewritten::default(), &|_, _| Ok(true));
        let outcomes = absolve(&roots, how, &Cancel::default(), &quiet);
        outcomes[0].result.as_ref().expect("copied").details_kept
    };
    let one_alone = [[true, false, false], [false, true, false], [false, false, true]];
    assert_eq!((one_alone.map(kept), kept([false; 3])), ([true; 3], false));
}

#[test]
fn what_the_takeout_says_is_handed_on_with_what_the_copy_says_itself() {
    let told = RefCell::new(Vec::new());
    let keep = |job: &CopyJob, copy: &Facts| {
        let place = job.place.map(|place| (place.latitude(), place.longitude()));
        told.borrow_mut().push((job.taken, place, job.caption.clone(), copy.local.is_some()));
        Ok(false)
    };
    let plain = jpeg(120, 90, 77);
    drop(copied(&plain, &keep));
    let dated = with_exif(&plain, TAKEN);
    let (world, _, _) = copied(&dated, &keep);
    let landed = fs::read(world.library.path().join("2024/2024-03-15/C.jpg")).unwrap();
    assert_eq!(landed, dated);
    let (taken, place) = (UtcSecond::from_unix(1_710_000_000), (48.8584, -2.2945));
    let wanted = |itself| (Some(taken), Some(place), Some("Tower".to_owned()), itself);
    assert_eq!(told.into_inner(), [wanted(false), wanted(true)]);
}

#[test]
fn a_video_is_handed_on_with_when_it_says_it_was_made() {
    let said = RefCell::new(Vec::new());
    let keep = |_: &CopyJob, copy: &Facts| {
        said.borrow_mut().push(copy.utc.map(UtcSecond::unix));
        Ok(true)
    };
    let (video, json) = (android_video(1_710_498_030), sidecar(1_710_000_000, GEO));
    drop(copied_from(world_of("C.mp4", (&video, json.as_bytes())), &keep));
    assert_eq!(said.into_inner(), [Some(1_710_498_030)]);
}

#[test]
fn what_cannot_be_kept_is_told_and_the_copy_stays() {
    let (world, _, outcomes) = copied(&jpeg(120, 90, 77), &|_, _| Err(io::Error::other("full")));
    let failed = outcomes[0].result.as_ref().unwrap_err();
    assert!(matches!(failed, CopyError::Details(_)));
    assert!(failed.to_string().ends_with("could not be kept: full"), "{failed}");
    assert!(world.library.path().join(LANDED).exists());
}

#[test]
fn a_copied_photo_counts_as_imported_on_the_next_scan() {
    let (_world, roots, _) = copied(&jpeg(120, 90, 77), NOTHING);
    let quick = run_quick(&roots);
    let is_exact =
        |verdict: &Verdict| matches!(verdict, Verdict::Covered { tier: sin_core::Tier::Exact, .. });
    assert!(is_exact(&quick.judgements[0].verdict));
    let options = ScanOptions::new(Thoroughness::Deep);
    let deep = scan(&roots, &options, &Cancel::default(), &quiet).unwrap();
    assert!(is_exact(&deep.judgements[0].verdict));
}

#[test]
fn a_photo_an_earlier_version_wrote_its_time_into_still_counts_as_imported() {
    let plain = jpeg(120, 90, 77);
    let world = world((&plain, sidecar(1_710_000_000, GEO).as_bytes()));
    let written = with_exif(&plain, "2024:03:09 16:00:00");
    put(world.library.path(), LANDED, &written);
    let [now, first] = [&written, &plain].map(|bytes| sin_engine::hash_of(bytes));
    let ledger = format!("{now}\t{first}\n");
    put(world.library.path(), ".original-sin/imported.tsv", ledger.as_bytes());
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    assert!(matches!(
        found.judgements[0].verdict,
        Verdict::Covered { tier: sin_core::Tier::Exact, .. }
    ));
}

#[test]
fn deleting_the_copy_makes_the_takeout_photo_importable_again() {
    let (world, roots, _) = copied(&jpeg(120, 90, 77), NOTHING);
    fs::remove_file(world.library.path().join(LANDED)).unwrap();
    assert_eq!(run_quick(&roots).judgements[0].verdict, Verdict::Import);
}

#[test]
fn a_jpeg_that_once_crashed_the_exif_writer_is_copied_safely() {
    const FOUND_BY_FUZZING: &[u8] = include_bytes!("fixtures/fuzz-found-jpeg.bin");
    let split = usize::from(u16::from_be_bytes([FOUND_BY_FUZZING[0], FOUND_BY_FUZZING[1]]));
    let (photo, json) = FOUND_BY_FUZZING[2..].split_at(split);
    let (_world, _, outcomes) = copied_with((photo, json), NOTHING);
    assert!(outcomes.iter().all(|o| o.result.is_ok()), "{outcomes:?}");
}

#[test]
fn copying_clears_what_a_crash_left_in_its_folders_long_ago() {
    let (world, roots, jobs) = told();
    let folder = world.library.path().join(jobs[0].to.parent().expect("a folder"));
    std::fs::create_dir_all(&folder).expect("made");
    let left = folder.join(".old.jpg.1.original-sin-partial");
    let file = std::fs::File::create(&left).expect("made");
    file.set_modified(std::time::UNIX_EPOCH).expect("dated");
    drop(file);
    let how: (&[CopyJob], _, Keep<'_>) = (&jobs, &Rewritten::default(), &|_, _| Ok(true));
    let outcomes = absolve(&roots, how, &Cancel::default(), &quiet);
    assert!(outcomes[0].result.is_ok() && !left.exists());
}
