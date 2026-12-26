//! Zips whose folders and files have names that Windows gives none, and
//! albums that say no more than their title.
use std::path::Path;

use sin_engine::read_takeout_file;

mod support;
use support::{World, copied, jobs_of, jpeg, roots, run_quick, sidecar, world, zip_of};

const PHOTOS: &str = "Takeout/Google Photos";
const NAMES: [(&str, &str); 4] =
    [("Rome.", "a.jpg"), ("Oslo ", "b.jpg"), ("D: Why?", "c: d.jpg"), ("con", "nul.jpg")];

/// Two zips of an export: the albums' files in one, their photos in the
/// other.
fn odd() -> World {
    let world = world();
    let (mut albums, mut photos) = (Vec::new(), Vec::new());
    for (shade, (folder, name)) in (1..).zip(NAMES) {
        let title = format!(r#"{{"title":"{}"}}"#, folder.trim());
        albums.push((format!("{PHOTOS}/{folder}/metadata.json"), title.into_bytes()));
        albums.push((format!("{PHOTOS}/{folder}/{name}.json"), sidecar(1_710_000_000, "").into()));
        photos.push((format!("{PHOTOS}/{folder}/{name}"), jpeg(40, 30, shade * 40)));
    }
    photos.push(("../out.jpg".into(), jpeg(40, 30, 250)));
    for (part, files) in [("001", &albums), ("002", &photos)] {
        let files: Vec<_> = files.iter().map(|(name, bytes)| (&**name, &**bytes)).collect();
        zip_of(&world.takeout.path().join(format!("takeout-20250429T152021Z-{part}.zip")), &files);
    }
    world
}

#[test]
fn every_photo_and_album_is_found_whatever_its_name() {
    let world = odd();
    let roots = roots(world.library.path(), world.takeout.path());
    let found = run_quick(&roots);
    assert_eq!(found.takeout.len(), NAMES.len());
    for (facts, brought) in found.takeout.iter().map(|f| (f, &found.keepsakes.brought[f.path()])) {
        assert!(facts.utc.is_some(), "its own file is found: {facts:?}");
        let folder = facts.path().parent().and_then(Path::file_name);
        let folder = folder.map(|name| name.to_string_lossy().trim().to_owned());
        assert_eq!(brought.albums.iter().cloned().collect::<Vec<_>>(), [folder.expect("folder")]);
        let bytes = read_takeout_file(&roots, facts.path()).expect("read");
        assert_eq!(u64::try_from(bytes.len()), Ok(facts.bytes));
    }
}

#[test]
fn a_file_with_no_place_in_the_zip_is_told_of() {
    let world = odd();
    let unreadable = run_quick(&roots(world.library.path(), world.takeout.path())).unreadable;
    assert_eq!(unreadable.len(), 1, "{unreadable:?}");
    let one = &unreadable[0];
    assert!(one.path.ends_with("takeout-20250429T152021Z-002.zip"), "{one:?}");
    assert!(one.reason.contains("../out.jpg"), "{one:?}");
}

#[test]
fn copies_get_names_that_every_system_allows() {
    let world = odd();
    let roots = roots(world.library.path(), world.takeout.path());
    let jobs = jobs_of(run_quick(&roots));
    let outcomes = copied(&roots, &jobs);
    assert!(outcomes.iter().all(|outcome| outcome.result.is_ok()), "{outcomes:?}");
    let mut names: Vec<_> = jobs.iter().filter_map(|job| job.to.file_name()?.to_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["_nul.jpg", "a.jpg", "b.jpg", "c_ d.jpg"]);
    assert!(jobs.iter().all(|job| world.library.path().join(&job.to).is_file()));
}

#[test]
fn a_name_written_the_long_way_is_read_as_the_file_it_is() {
    let world = world();
    let (first, second) = (jpeg(40, 30, 1), jpeg(40, 30, 99));
    let files: [(&str, &[u8]); 2] = [("T/a.jpg", &first), ("T/.//x/../b.jpg", &second)];
    zip_of(&world.takeout.path().join("part.zip"), &files);
    let roots = roots(world.library.path(), world.takeout.path());
    let read = |path: &str| read_takeout_file(&roots, Path::new(path)).ok();
    assert_eq!(run_quick(&roots).takeout.len(), 2);
    assert_eq!(read("part.zip/T/b.jpg"), Some(second));
    assert_eq!(read("part.zip/T/a.jpg"), Some(first));
    assert_eq!(read("part.zip/T/c.jpg"), None);
}
