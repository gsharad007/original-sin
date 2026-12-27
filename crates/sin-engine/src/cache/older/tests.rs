use std::fs;

use sin_core::{Facts, LocalSecond};

use super::super::tests::{item, known};
use super::super::{Cache, Item, record_of};
use super::*;

mod mixed;

/// Longer than any Live Photo's video.
const LONG: u64 = LiveId::MOST_VIDEO_BYTES + 1;

/// The key of a file as older versions kept it, to the second.
fn key_then(item: &Item) -> Key {
    let modified = item.modified.map(|changed| changed.second().unix());
    Key { modified, ..super::super::key_of(item) }
}

/// The cache as `version` stored these records.
fn stored_by<R: Serialize>(version: u32, entries: Vec<(Key, R)>, file: &Path) -> Cache {
    fs::write(file, postcard::to_stdvec(&(version, entries)).expect("encode")).expect("write");
    Cache::load(Some(file))
}

/// A version 3 scan keeps its long videos; its photos and short videos
/// are read again.
#[test]
fn a_version_three_scan_keeps_only_its_long_videos() {
    let folder = tempfile::tempdir().expect("temp");
    let record = || Basics {
        content: [5; 32],
        local: Some(9),
        shape: None,
        camera: None,
        visual: None,
        place: None,
        utc: Some(7),
    };
    let names = [("a.jpg", LONG), ("clip.mp4", LONG), ("live.mov", 3 << 20)];
    let entries = Vec::from(names.map(|(name, bytes)| (key_then(&item(name, bytes)), record())));
    let cache = stored_by(3, entries, &folder.path().join("three"));
    let video = cache.lookup(&item("clip.mp4", LONG)).expect("kept");
    let when = (Some(LocalSecond::from_unix(9)), Some(UtcSecond::from_unix(7)));
    assert_eq!((video.local, video.utc), when);
    assert!(cache.lookup(&item("a.jpg", LONG)).is_none());
    assert!(cache.lookup(&item("live.mov", 3 << 20)).is_none(), "maybe a Live Photo's");
}

/// The record as version 6 or 7 kept it.
fn seven(facts: &Facts) -> RecordSeven {
    let Record { basics, said, live, .. } = record_of(facts);
    RecordSeven { basics, said, live }
}

/// What a photo looked like is worked out again, with the fraction of its
/// second, and the rest is kept.
#[test]
fn a_version_seven_scan_keeps_all_but_the_looks() {
    let folder = tempfile::tempdir().expect("temp");
    let entries = vec![(key_then(&item("a.jpg", 1)), seven(&known("a.jpg")))];
    let cache = stored_by(7, entries, &folder.path().join("seven"));
    let found = cache.lookup(&item("a.jpg", 1)).expect("kept");
    assert_eq!((found.visual, found.fraction), (None, None));
    assert_eq!((found.local, found.said), (known("a.jpg").local, known("a.jpg").said));
}

#[test]
fn a_version_six_scan_reads_photos_without_a_date_again() {
    let folder = tempfile::tempdir().expect("temp");
    let (dated, mut undated) = (seven(&known("a.jpg")), seven(&known("b.jpg")));
    undated.basics = Basics { local: None, utc: None, ..undated.basics };
    let entries =
        vec![(key_then(&item("a.jpg", 1)), dated), (key_then(&item("b.jpg", 2)), undated)];
    let cache = stored_by(6, entries, &folder.path().join("six"));
    assert!(cache.lookup(&item("a.jpg", 1)).is_some());
    assert!(cache.lookup(&item("b.jpg", 2)).is_none());
}

/// A video giving only universal time, as version 4 or 5 kept it on a
/// clock `ahead` seconds from it.
fn video_five(ahead: i64) -> RecordFive {
    let utc = 1_700_000_000;
    let Record { basics, said, .. } = record_of(&known("x"));
    let (local, utc) = (Some(utc + ahead), Some(utc));
    RecordFive { basics: Basics { local, utc, ..basics }, said }
}

/// A version 4 scan kept a video given only in universal time on this
/// computer's clock; that clock is worked out again now. Version 5
/// kept no such clock, so the clocks it kept are the videos' own.
#[test]
fn a_version_four_scan_forgets_the_clocks_it_guessed() {
    let folder = tempfile::tempdir().expect("temp");
    let utc = UtcSecond::from_unix(1_700_000_000);
    let here = crate::video::offset_then(utc, &jiff::tz::TimeZone::system()).expect("an offset");
    let entries = || {
        let names = [("guessed.mp4", here), ("iphone.mov", here + 1800), ("a.jpg", here)];
        Vec::from(names.map(|(name, ahead)| (key_then(&item(name, LONG)), video_five(ahead))))
    };
    let four = stored_by(4, entries(), &folder.path().join("four"));
    assert_eq!(four.lookup(&item("guessed.mp4", LONG)).expect("kept").local, None);
    let iphone = four.lookup(&item("iphone.mov", LONG)).expect("kept");
    assert_eq!(iphone.local, Some(LocalSecond::from_unix(utc.unix() + here + 1800)));
    assert!(four.lookup(&item("a.jpg", LONG)).is_none(), "photos are read again");
    let five = stored_by(5, entries(), &folder.path().join("five"));
    let own = five.lookup(&item("guessed.mp4", LONG)).expect("kept").local;
    assert_eq!(own, Some(LocalSecond::from_unix(utc.unix() + here)));
}

/// What a photo is not hashed to: only a scan can say it is.
const KEPT: sin_core::ContentHash = sin_core::ContentHash::from_bytes([9; 32]);

/// Reads a library twice, its scan put back in between to one that an
/// older `version` kept as `kept` makes it.
fn read_again<R: Serialize>(
    (name, photo): (&str, &[u8]),
    version: u32,
    kept: impl Fn(Facts) -> R,
) -> [Facts; 2] {
    let (library, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    fs::write(library.path().join(name), photo).expect("photo");
    let index = || {
        let cancel = crate::Cancel::default();
        let memory = crate::Memory { folder: Some(cache.path()), again: false };
        let found = crate::index(library.path(), memory, &cancel, &|_| {});
        found.expect("index").facts.remove(0)
    };
    let first = index();
    let file = super::super::file_for(cache.path(), library.path());
    let entries: Vec<(Key, Record)> = entries_of(&fs::read(&file).expect("scan")).expect("entries");
    let second =
        |key: Key| Key { modified: key.modified.map(|n| n.div_euclid(1_000_000_000)), ..key };
    let older = entries.into_iter().map(|(key, _)| (second(key), kept(first.clone()))).collect();
    let photo = item(name, 1);
    assert!(stored_by(version, older, &file).lacks_details(&photo));
    let second = index();
    assert!(!Cache::load(Some(&file)).lacks_details(&photo));
    [first, second]
}

/// Version 8 did not note how cameras were set, nor how they spell their
/// names: that alone is read from each photo, once.
#[test]
fn a_version_eight_scan_is_kept_and_what_it_says_of_cameras_read() {
    let mut said = crate::shot::tests::settings().to_vec();
    said.push(crate::fixture::text(exif::Tag::Model, "Canon EOS R3"));
    let photo = crate::shot::tests::photo(&said);
    let (content, camera) = (KEPT, sin_core::Camera::parse("canon eos r3"));
    let [first, second] = read_again(("a.jpg", &photo), 8, |facts| {
        let Record { basics, said, live, fraction, .. } =
            record_of(&Facts { content, camera: camera.clone(), ..facts });
        RecordEight { basics, said, live, fraction }
    });
    assert_eq!(second.content, content, "the photo is not hashed again");
    assert_eq!(second.camera.as_ref().map(sin_core::Camera::name), Some("Canon EOS R3"));
    assert!(second.shot.is_some() && second.shot == first.shot);
}

/// Version 9 read no details of raw files that are not plain TIFF: they are
/// read once, and the rest is kept.
#[test]
fn a_version_nine_scan_is_kept_and_what_raw_files_say_read() {
    let taken = crate::fixture::text(exif::Tag::DateTimeOriginal, "2024:05:06 07:08:09");
    let jpeg = crate::shot::tests::photo(&[taken]);
    let tiff = crate::jpeg::exif(&jpeg).expect("details");
    let olympus = [b"MMOR", tiff.get(4..).expect("the rest")].concat();
    let [first, second] = read_again(("a.orf", &olympus), 9, |facts| {
        record_of(&Facts { content: KEPT, local: None, ..facts })
    });
    assert!(first.local.is_some() && second.local == first.local);
    assert_eq!(second.content, KEPT, "the photo is not hashed again");
}

#[test]
fn a_version_twelve_scan_is_kept_with_the_looks_of_its_photos() {
    let folder = tempfile::tempdir().expect("temp");
    let entries = vec![(key_then(&item("a.jpg", 1)), record_of(&known("a.jpg")))];
    let cache = stored_by(12, entries, &folder.path().join("twelve"));
    let photo = item("a.jpg", 1);
    assert_eq!(cache.lookup(&photo).expect("kept").visual, known("a.jpg").visual);
    assert!(!cache.lacks_details(&photo) && cache.is_mixed());
    let [(found, facts)] = &cache.items()[..] else { panic!("one is kept") };
    let second = photo.modified.map(super::super::Changed::second);
    assert_eq!(
        (found.modified.map(super::super::Changed::second), facts.modified),
        (second, second)
    );
}
