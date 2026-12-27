//! Scans that took what a Takeout says for what its files say.

use super::super::super::{Changed, file_for};
use super::*;

/// The library's, the Takeout's and the cache's folder, and a photo's bytes.
fn folders() -> ([tempfile::TempDir; 3], Vec<u8>) {
    let folder = |_| tempfile::tempdir().expect("temp");
    (std::array::from_fn(folder), crate::shot::tests::photo(&[]))
}

/// What a quick comparison finds in the Takeout.
fn scanned(roots: &sin_core::Roots, cache: &Path, again: bool) -> Vec<Facts> {
    let options = crate::ScanOptions {
        cache_folder: Some(cache.into()),
        again,
        ..crate::ScanOptions::new(crate::Thoroughness::Quick)
    };
    crate::scan(roots, &options, &crate::Cancel::default(), &|_| {}).expect("scan").takeout
}

/// The file these facts were read from.
fn item_of(facts: &Facts) -> Item {
    Item {
        relative: facts.path.clone(),
        kind: facts.kind,
        modified: facts.modified.map(Changed::from_second),
        crc: 0,
        ..item("", facts.bytes)
    }
}

/// Version 12 kept what a Takeout says of a file as what the file says: it
/// goes once the file beside it does.
#[test]
fn a_version_twelve_scan_of_a_takeout_forgets_what_google_said() {
    let ([library, takeout, cache], photo) = folders();
    for name in ["a.jpg", "b.mp4", "c.mp4"] {
        fs::write(takeout.path().join(name), &photo).expect("write");
    }
    let json = takeout.path().join("b.mp4.json");
    fs::write(&json, r#"{"photoTakenTime":{"timestamp":"7"}}"#).expect("write");
    let roots = crate::choose_roots(library.path(), takeout.path()).expect("roots");
    let scan = || scanned(&roots, cache.path(), false);
    let first = scan();
    let file = file_for(cache.path(), roots.takeout().path());
    let mixed = first.iter().map(|facts| {
        let utc = Some(UtcSecond::from_unix(if facts.path.starts_with("c.mp4") { 8 } else { 7 }));
        let kept = Facts { utc, place: known("a.jpg").place, ..facts.clone() };
        (key_then(&item_of(facts)), record_of(&kept))
    });
    drop(stored_by(12, mixed.collect(), &file));
    let second = scan();
    fs::remove_file(json).expect("gone");
    for (again, videos) in [(second, [Some(7), Some(8)]), (scan(), [None, Some(8)])] {
        assert!(again.iter().all(|facts| facts.place.is_none()));
        let taken = again.iter().map(|facts| facts.taken_utc().map(UtcSecond::unix));
        assert_eq!(taken.collect::<Vec<_>>(), [None, videos[0], videos[1]]);
    }
}

/// A scan of this version is taken at its word: nothing is taken from it or
/// read again, and a photo read again on purpose keeps what it looked like.
#[test]
fn a_scan_of_this_version_is_kept_as_it_is() {
    let ([library, takeout, cache], photo) = folders();
    let second = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    for name in ["a.jpg", "c.mp4"] {
        let file = takeout.path().join(name);
        fs::write(&file, &photo).expect("write");
        let opened = fs::File::options().write(true).open(&file).expect("open");
        opened.set_modified(second).expect("set");
    }
    let roots = crate::choose_roots(library.path(), takeout.path()).expect("roots");
    let scan = |again| scanned(&roots, cache.path(), again);
    let known = known("a.jpg");
    let entries = scan(false).into_iter().map(|facts| {
        let key = super::super::super::key_of(&item_of(&facts));
        let kept = Facts { place: known.place, visual: known.visual, cut_short: true, ..facts };
        (key, record_of(&kept))
    });
    let file = file_for(cache.path(), roots.takeout().path());
    drop(stored_by(super::super::super::VERSION, entries.collect(), &file));
    let kept = scan(false);
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().all(|facts| facts.place == known.place && facts.cut_short));
    let read = scan(true);
    assert!(read.iter().all(|facts| facts.place.is_none() && facts.visual == known.visual));
}
