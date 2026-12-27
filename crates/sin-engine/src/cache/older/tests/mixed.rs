//! Scans that took what a Takeout says for what its files say.

use super::super::super::{Changed, file_for};
use super::*;

/// Version 12 kept what a Takeout says of a file as what the file says: it
/// goes once the file beside it does.
#[test]
fn a_version_twelve_scan_of_a_takeout_forgets_what_google_said() {
    let temp = || tempfile::tempdir().expect("temp");
    let (library, takeout, cache) = (temp(), temp(), temp());
    let photo = crate::shot::tests::photo(&[]);
    for name in ["a.jpg", "b.mp4", "c.mp4"] {
        fs::write(takeout.path().join(name), &photo).expect("write");
    }
    let json = takeout.path().join("b.mp4.json");
    fs::write(&json, r#"{"photoTakenTime":{"timestamp":"7"}}"#).expect("write");
    let roots = crate::choose_roots(library.path(), takeout.path()).expect("roots");
    let scan = || {
        let options = crate::ScanOptions {
            cache_folder: Some(cache.path().into()),
            ..crate::ScanOptions::new(crate::Thoroughness::Quick)
        };
        crate::scan(&roots, &options, &crate::Cancel::default(), &|_| {}).expect("scan").takeout
    };
    let first = scan();
    let file = file_for(cache.path(), roots.takeout().path());
    let mixed = first.iter().map(|facts| {
        let utc = Some(UtcSecond::from_unix(if facts.path.starts_with("c.mp4") { 8 } else { 7 }));
        let kept = Facts { utc, place: known("a.jpg").place, ..facts.clone() };
        let bytes = u64::try_from(photo.len()).expect("small");
        let modified = facts.modified.map(Changed::from_second);
        let of = Item {
            relative: facts.path.clone(),
            kind: facts.kind,
            modified,
            crc: 0,
            ..item("", bytes)
        };
        (key_then(&of), record_of(&kept))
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
