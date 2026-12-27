//! What Google says of photos, and photos thrown away.

use std::fs;

use sin_core::{Doubt, Verdict};
use sin_engine::{ScanOptions, Thoroughness};
use tempfile::TempDir;

use super::shot;
use super::support::{jpeg, put, roots, run_quick, run_with, sidecar, world};

/// The Takeout's photo, scanned again and again with these words beside it.
fn times_told(beside: &[Option<&str>]) -> Vec<sin_core::Facts> {
    let (world, cache) = (world(), TempDir::new().unwrap());
    let cache_folder = Some(cache.path().into());
    let options = ScanOptions { cache_folder, ..ScanOptions::new(Thoroughness::Quick) };
    put(world.takeout.path(), "A.jpg", &jpeg(400, 300, 10));
    let file = world.takeout.path().join("A.jpg.json");
    let read = |json: Option<&str>| {
        match json {
            Some(json) => fs::write(&file, json).unwrap(),
            None => drop(fs::remove_file(&file)),
        }
        let roots = roots(world.library.path(), world.takeout.path());
        run_with(&roots, &options).takeout.remove(0)
    };
    beside.iter().copied().map(read).collect()
}

#[test]
fn what_google_said_of_a_photo_goes_when_the_file_that_says_it_does() {
    let said = |taken| sidecar(taken, r#","geoData":{"latitude":1.5,"longitude":2.5}"#);
    let (first, second) = (said(1_710_000_000), said(1_720_000_000));
    let told = times_told(&[Some(&first), Some(&second), None]);
    let taken = |at: usize| told[at].taken_utc().map(sin_core::UtcSecond::unix);
    assert_eq!((taken(0), taken(1), taken(2)), (Some(1_710_000_000), Some(1_720_000_000), None));
    assert!(told[1].google.as_ref().is_some_and(|google| google.place.is_some()));
    assert!(told[2].google.is_none() && told[2].place.is_none() && told[2].local.is_none());
}

#[test]
fn a_photo_only_in_the_phones_bin_is_offered_and_one_in_googles_is_not_brought() {
    let world = world();
    put(world.library.path(), "2024/.trashed-1744119046-A.jpg", &shot(400, 300));
    put(world.library.path(), "2024/B.jpg", &shot(200, 150));
    put(world.takeout.path(), "Photos from 2024/A.jpg", &shot(400, 300));
    put(world.takeout.path(), "Trash/B.jpg", &shot(260, 195));
    let found = run_quick(&roots(world.library.path(), world.takeout.path()));
    let doubts: Vec<_> = found.judgements.iter().map(|judgement| &judgement.verdict).collect();
    let binned = |path: &str| vec![std::path::PathBuf::from(path)];
    let here = binned("2024/.trashed-1744119046-A.jpg");
    let expected = [
        Verdict::Review { doubt: Doubt::BinnedHere, candidates: here },
        Verdict::Review { doubt: Doubt::BinnedThere, candidates: binned("2024/B.jpg") },
    ];
    assert_eq!(doubts, expected.iter().collect::<Vec<_>>());
}
