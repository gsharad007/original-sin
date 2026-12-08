#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use image::DynamicImage;
use sin_engine::{Cancel, index, visual_hash_of};
use tempfile::TempDir;

mod support;
use support::{TAKEN, gradient, jpeg, put, quiet, with_exif, with_gps, zip_of};

fn indexed(root: &Path, cache: Option<&Path>) -> sin_engine::Index {
    index(root, cache, &Cancel::default(), &quiet).unwrap()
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
    assert!(index(library.path(), None, &cancel, &quiet).is_err());
}

#[test]
fn the_public_visual_hash_matches_a_resized_copy() {
    let big = DynamicImage::ImageRgb8(gradient(320, 240));
    let small = big.thumbnail(80, 60);
    assert!(visual_hash_of(&big).looks_like(visual_hash_of(&small)));
}
