#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use image::{DynamicImage, RgbImage};
use sin_catalog::{Collection, Edit, Meta, Query, Rating, Sort};
use sin_engine::Cancel;
use sin_library::picture::encode_jpeg;
use sin_library::{Looks, open, save_albums, write_meta};

fn photo(root: &Path, relative: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, encode_jpeg(&DynamicImage::ImageRgb8(RgbImage::new(20, 10)), 80)).unwrap();
}

#[test]
fn an_opened_library_carries_sidecars_albums_and_looks() {
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    photo(root.path(), "2024/a.jpg");
    photo(root.path(), "2024/b.jpg");
    let rated = Edit::Rate(Rating::new(5).unwrap()).applied(&Meta::default());
    write_meta(root.path(), Path::new("2024/a.jpg"), &rated).unwrap();
    let mut albums = sin_catalog::Albums::default();
    albums.add("Best", [Path::new("2024/b.jpg")]);
    save_albums(root.path(), &albums).unwrap();
    let opened = open(root.path(), Some(cache.path()), &Cancel::default(), &|_| {}).unwrap();
    let catalog = opened.catalog;
    assert_eq!(catalog.len(), 2);
    let five = catalog.select(&Collection::All, &Query::parse("rating:5"), Sort::default());
    assert_eq!(catalog.entries()[five[0]].name(), "a.jpg");
    let best =
        catalog.select(&Collection::Album("Best".into()), &Query::default(), Sort::default());
    assert_eq!(catalog.entries()[best[0]].name(), "b.jpg");
    assert!(catalog.entries().iter().all(|e| e.facts.visual.is_none()));
    assert!(cache.path().join("scans").is_dir());
}

#[test]
fn remembered_looks_are_attached_on_open() {
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    photo(root.path(), "a.jpg");
    let first = open(root.path(), Some(cache.path()), &Cancel::default(), &|_| {}).unwrap();
    let content = first.catalog.entries()[0].facts.content;
    let mut looks = Looks::default();
    looks.extend([(content, sin_core::VisualHash::from_bits(42))]);
    looks.save(cache.path()).unwrap();
    let second = open(root.path(), Some(cache.path()), &Cancel::default(), &|_| {}).unwrap();
    assert_eq!(second.catalog.entries()[0].facts.visual.map(sin_core::VisualHash::bits), Some(42));
}

#[test]
fn a_cancelled_open_stops() {
    let root = tempfile::tempdir().unwrap();
    photo(root.path(), "a.jpg");
    let cancel = Cancel::default();
    cancel.request();
    assert!(open(root.path(), None, &cancel, &|_| {}).is_err());
}
