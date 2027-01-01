//! What is known of the files of a library already, which are not read again.

use std::fs;
use std::path::{Path, PathBuf};

use sin_core::CopyJob;
use sin_engine::{Cancel, Index, Keep, Memory, Outcome, ScanOptions, Thoroughness, absolve, index};
use tempfile::TempDir;

mod support;
use support::{
    TAKEN, World, android_video, jobs_of, jpeg, put, quiet, roots, run_with, sidecar, with_exif,
    with_gps, world, zip_of,
};

const YEAR: &str = "Takeout/Google Photos/Photos from 2024";
const TIME: i64 = 1_710_000_000;

fn read(library: &Path, folder: Option<&Path>, again: bool) -> Index {
    index(library, Memory { folder, again }, &Cancel::default(), &quiet).unwrap_or_default()
}

fn options(cache: &TempDir) -> ScanOptions {
    let cache_folder = Some(cache.path().to_path_buf());
    ScanOptions { cache_folder, ..ScanOptions::new(Thoroughness::Quick) }
}

/// A Takeout with a photo of each sort in a zip: one that says all of itself,
/// one that only Google dates, one that nothing does, and a video.
fn sent() -> World {
    let world = world();
    let json = sidecar(TIME, "");
    let files = [
        ("a.jpg", with_exif(&jpeg(40, 30, 1), TAKEN)),
        ("b.jpg", with_gps(&jpeg(40, 30, 2))),
        ("b.jpg.json", json.into_bytes()),
        ("c.jpg", jpeg(40, 30, 3)),
        ("d.mp4", android_video(TIME)),
        ("e.jpg", b"\xff\xd8 broken off".to_vec()),
    ];
    let named = files.each_ref().map(|(name, bytes)| (format!("{YEAR}/{name}"), bytes));
    let entries: Vec<_> = named.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    zip_of(&world.takeout.path().join("takeout-001.zip"), &entries);
    world
}

/// Brings in all that is new, keeping what is read in this folder, and what
/// is said of each copy by `keep`.
fn merged_by(
    keep: Keep<'_>,
    (world, library): (&World, &Path),
    cache: &TempDir,
) -> (Vec<CopyJob>, Vec<Outcome>) {
    let roots = roots(library, world.takeout.path());
    let jobs = jobs_of(run_with(&roots, &options(cache)));
    let how = (jobs.as_slice(), Some(cache.path()), keep);
    let outcomes = absolve(&roots, how, &Cancel::default(), &quiet);
    (jobs, outcomes)
}

fn merged(world: &World, library: &Path, cache: &TempDir) -> (Vec<CopyJob>, Vec<Outcome>) {
    merged_by(&|_, _| Ok(true), (world, library), cache)
}

#[test]
fn copies_are_not_read_again_and_are_known_as_if_they_were() {
    let (world, cache) = (sent(), TempDir::new().unwrap());
    let library = world.library.path();
    put(library, "2020/here.jpg", &jpeg(40, 30, 9));
    let (_, outcomes) = merged(&world, library, &cache);
    assert!(outcomes.len() == 5 && outcomes.iter().all(|outcome| outcome.result.is_ok()));
    let known = read(library, Some(cache.path()), false);
    assert_eq!((known.reuse.kept, known.reuse.read), (6, 0));
    assert_eq!(known.facts, read(library, None, true).facts, "as read anew");
}

#[test]
fn a_copy_changed_since_is_read_again() {
    let (world, cache) = (sent(), TempDir::new().unwrap());
    let library = world.library.path();
    let (jobs, _) = merged(&world, library, &cache);
    put(library, jobs[0].to.to_str().unwrap(), &jpeg(50, 30, 77));
    let found = read(library, Some(cache.path()), false);
    assert_eq!((found.reuse.kept, found.reuse.read), (4, 1));
    assert_eq!(found.facts, read(library, None, true).facts);
}

#[test]
fn copies_are_known_though_what_was_said_of_them_could_not_be_kept() {
    let (world, cache) = (sent(), TempDir::new().unwrap());
    let library = world.library.path();
    let failing: Keep<'_> = &|_, _| Err(std::io::ErrorKind::PermissionDenied.into());
    let (_, outcomes) = merged_by(failing, (&world, library), &cache);
    assert!(outcomes.iter().any(|outcome| outcome.result.is_err()));
    assert_eq!(read(library, Some(cache.path()), false).reuse.read, 0);
}

#[test]
fn nothing_is_kept_where_nothing_is_to_be() {
    let (world, cache) = (sent(), TempDir::new().unwrap());
    let roots = roots(world.library.path(), world.takeout.path());
    let jobs = jobs_of(run_with(&roots, &ScanOptions::new(Thoroughness::Quick)));
    drop(support::copied(&roots, &jobs));
    assert_eq!(read(world.library.path(), Some(cache.path()), false).reuse.kept, 0);
}

/// Another way to the folder, which the system has its own name for.
#[cfg(unix)]
fn another_way(folder: &Path, holder: &TempDir) -> PathBuf {
    let link = holder.path().join("link");
    std::os::unix::fs::symlink(folder, &link).map(|()| link).unwrap_or_default()
}

/// On Windows the system's own name for a folder always differs.
#[cfg(windows)]
fn another_way(folder: &Path, _: &TempDir) -> PathBuf {
    folder.to_path_buf()
}

#[test]
fn a_library_opened_before_is_not_read_again_to_compare_a_takeout_with_it() {
    let (world, cache, holder) = (sent(), TempDir::new().unwrap(), TempDir::new().unwrap());
    let library = another_way(world.library.path(), &holder);
    assert_ne!(library, fs::canonicalize(&library).unwrap());
    put(&library, "2020/here.jpg", &jpeg(40, 30, 9));
    assert_eq!(read(&library, Some(cache.path()), false).reuse.read, 1);
    let roots = roots(&library, world.takeout.path());
    assert_eq!(run_with(&roots, &options(&cache)).reuse.kept, 1);
    merged(&world, &library, &cache);
    assert_eq!(read(&library, Some(cache.path()), false).reuse.read, 0);
}

#[test]
fn what_is_tucked_away_is_not_read_again_after_the_library_was_browsed() {
    let (world, cache) = (sent(), TempDir::new().unwrap());
    let library = world.library.path();
    put(library, ".trash/binned.jpg", &jpeg(40, 30, 9));
    put(library, "2020/here.jpg", &jpeg(40, 30, 8));
    let roots = roots(library, world.takeout.path());
    assert_eq!(run_with(&roots, &options(&cache)).reuse.kept, 0);
    for _ in 0..2 {
        assert_eq!(read(library, Some(cache.path()), false).facts.len(), 1, "it is not shown");
    }
    let again = run_with(&roots, &options(&cache)).reuse;
    assert_eq!((again.kept, again.read), (7, 0));
}
