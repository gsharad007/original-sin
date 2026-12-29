//! Reading one library folder on its own, for browsing.
#![expect(clippy::unwrap_used, reason = "a test stops at the first broken expectation")]

use std::path::{Path, PathBuf};

use image::DynamicImage;
use sin_engine::{Cancel, Memory, held_now, index, moved, visual_hash_of};
use tempfile::TempDir;

mod support;
mod videos;
use support::{TAKEN, gradient, jpeg, put, quiet, with_exif, with_gps, zip_of};

fn indexed(root: &Path, folder: Option<&Path>) -> sin_engine::Index {
    index(root, Memory { folder, again: false }, &Cancel::default(), &quiet).unwrap()
}

/// Puts these bytes in a file and says it was last changed `nanos` after a
/// second.
fn changed(file: &Path, bytes: &[u8], nanos: u64) {
    std::fs::write(file, bytes).unwrap();
    let time =
        std::time::UNIX_EPOCH + std::time::Duration::from_nanos(nanos + 1_700_000_000_000_000_000);
    std::fs::File::options().write(true).open(file).unwrap().set_modified(time).unwrap();
}

#[test]
fn a_file_changed_within_a_second_is_read_and_one_changed_unseen_is_found_by_reading_all() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let file = library.path().join("a.jpg");
    let photo = |shade: u8| [&jpeg(8, 8, 1)[..], &[shade]].concat();
    let read = |again| {
        let memory = Memory { folder: Some(cache.path()), again };
        let mut found = index(library.path(), memory, &Cancel::default(), &quiet).unwrap();
        let reuse = found.reuse;
        (found.facts.remove(0).content, (reuse.kept, reuse.read, reuse.altered.len()))
    };
    changed(&file, &photo(1), 100);
    let (first, reuse) = read(false);
    assert_eq!(reuse, (0, 1, 0));
    assert_eq!(read(false), (first, (1, 0, 0)));
    changed(&file, &photo(2), 200);
    let (second, reuse) = read(false);
    assert!(second != first && reuse == (0, 1, 0));
    changed(&file, &photo(3), 200);
    assert_eq!(read(false), (second, (1, 0, 0)), "its size and time say it is the same");
    let (third, reuse) = read(true);
    assert!(third != second && reuse == (0, 1, 1), "{reuse:?}");
    assert_eq!(read(true), (third, (0, 1, 0)));
}

#[test]
fn a_file_the_app_moved_is_not_read_again() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "a.jpg", &jpeg(8, 8, 1));
    let first = indexed(library.path(), Some(cache.path()));
    let (from, to) = (PathBuf::from("a.jpg"), PathBuf::from("b.jpg"));
    std::fs::rename(library.path().join(&from), library.path().join(&to)).unwrap();
    moved(library.path(), cache.path(), &[(from, to)]).unwrap();
    let second = indexed(library.path(), Some(cache.path()));
    assert_eq!((second.reuse.kept, second.reuse.read), (1, 0));
    assert_eq!(second.facts[0].content, first.facts[0].content);
}

#[test]
fn a_scan_that_cannot_be_kept_says_why() {
    let (library, folder) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "a.jpg", &jpeg(8, 8, 1));
    let file = folder.path().join("a file");
    std::fs::write(&file, b"").unwrap();
    let found = indexed(library.path(), Some(&file));
    assert!(found.facts.len() == 1 && found.unkept.is_some());
    assert_eq!(indexed(library.path(), Some(folder.path())).unkept, None);
}

#[test]
fn a_library_index_reads_time_camera_place_and_file_dates() {
    let library = TempDir::new().unwrap();
    put(library.path(), "2024/a.jpg", &with_exif(&jpeg(16, 8, 10), TAKEN));
    put(library.path(), "2024/b.jpg", &with_gps(&jpeg(16, 8, 20)));
    let found = indexed(library.path(), None);
    assert_eq!(found.facts.len(), 2);
    let a = found.facts.iter().find(|f| f.path.ends_with("a.jpg")).unwrap();
    assert!(a.local.is_some() && a.camera.is_some() && a.modified.is_some());
    let b = found.facts.iter().find(|f| f.path.ends_with("b.jpg")).unwrap();
    let place = b.place.expect("place");
    assert!((place.latitude() - 51.5).abs() < 1e-6);
    assert!((place.longitude() + 0.125).abs() < 1e-6);
    assert_eq!(place.altitude(), Some(-35.0));
}

#[test]
fn places_survive_the_cache() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    put(library.path(), "b.jpg", &with_gps(&jpeg(16, 8, 20)));
    let first = indexed(library.path(), Some(cache.path()));
    let second = indexed(library.path(), Some(cache.path()));
    assert_eq!(first.facts[0].place, second.facts[0].place);
    assert!(second.facts[0].place.is_some() && second.facts[0].modified.is_some());
}

#[test]
fn what_a_few_photos_hold_now_is_read_without_the_rest() {
    let (library, cache) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    for (name, shade) in [("a.jpg", 10), ("trip/b.jpg", 20), ("c.jpg", 30)] {
        put(library.path(), name, &jpeg(16, 8, shade));
    }
    let before = indexed(library.path(), Some(cache.path())).facts;
    put(library.path(), "trip/b.jpg", &jpeg(24, 8, 90));
    let asked = ["a.jpg", "trip/b.jpg", "gone.jpg"].map(PathBuf::from);
    let now = held_now(library.path(), cache.path(), &asked);
    let paths: Vec<_> = now.iter().map(|fact| &fact.path).collect();
    assert_eq!(paths, [&asked[0], &asked[1]]);
    let was = |path| before.iter().find(|fact| &fact.path == path).unwrap().content;
    assert!(now[0].content == was(&asked[0]) && now[1].content != was(&asked[1]));
}

#[test]
fn zips_and_hidden_folders_in_a_library_are_not_browsed() {
    let library = TempDir::new().unwrap();
    put(library.path(), "loose.jpg", &jpeg(8, 8, 1));
    zip_of(&library.path().join("old.zip"), &[("inside.jpg", &jpeg(8, 8, 2))]);
    put(library.path(), ".picasaoriginals/loose.jpg", &jpeg(8, 8, 3));
    put(library.path(), "a/@eaDir/thumb.jpg", &jpeg(8, 8, 4));
    let found = indexed(library.path(), None);
    let names: Vec<_> = found.facts.iter().map(|f| f.path.clone()).collect();
    assert_eq!(names, [Path::new("loose.jpg")]);
}

#[test]
fn a_cancelled_index_stops() {
    let library = TempDir::new().unwrap();
    put(library.path(), "a.jpg", &jpeg(8, 8, 1));
    let cancel = Cancel::default();
    cancel.request();
    assert!(index(library.path(), Memory::default(), &cancel, &quiet).is_err());
}

#[test]
fn the_public_visual_hash_matches_a_resized_copy() {
    let big = DynamicImage::ImageRgb8(gradient(320, 240));
    let small = big.thumbnail(80, 60);
    assert!(visual_hash_of(&big).looks_like(visual_hash_of(&small)));
}
