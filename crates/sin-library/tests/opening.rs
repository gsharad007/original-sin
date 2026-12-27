//! Opening a library: sidecars, albums, what photos say and the looks
//! remembered.
#![expect(clippy::indexing_slicing, reason = "a test stops at the first broken expectation")]
#![expect(clippy::unwrap_used, reason = "a test stops at the first broken expectation")]

use std::fs;
use std::path::Path;

use image::{DynamicImage, RgbImage};
use sin_catalog::{Collection, Edit, Meta, Query, Rating, Sort};
use sin_engine::Cancel;
use sin_imaging::kept::Kept;
use sin_imaging::picture::encode_jpeg;
use sin_library::{open, save_albums, write_meta, write_meta_of};
use sin_sight::looks::Looks;

fn opened(root: &Path, cache: &Path) -> sin_library::Opened {
    let cached = sin_library::Cached { folder: Some(cache), again: false };
    open(root, cached, &Cancel::default(), &|_| {}).unwrap()
}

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
    let opened = opened(root.path(), cache.path());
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

/// A JPEG whose own packet gives four stars and a tag, as Lightroom
/// writes it.
fn saying(root: &Path, relative: &str) {
    let said = Edit::Rate(Rating::new(4).unwrap()).applied(&Meta::default());
    let packet = sin_catalog::xmp::write(None, &said);
    let payload = [&b"http://ns.adobe.com/xap/1.0/\0"[..], packet.as_bytes()].concat();
    let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
    let jpeg = encode_jpeg(&DynamicImage::ImageRgb8(RgbImage::new(20, 10)), 80);
    let segment = [&[0xFF, 0xE1][..], &length, &payload].concat();
    fs::write(root.join(relative), [&jpeg[..2], &segment, &jpeg[2..]].concat()).unwrap();
}

#[test]
fn what_photos_say_of_themselves_counts_until_they_have_sidecars() {
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    saying(root.path(), "a.jpg");
    saying(root.path(), "b.jpg");
    write_meta(root.path(), Path::new("b.jpg"), &Meta::default()).unwrap();
    for _ in 0..2 {
        let opened = opened(root.path(), cache.path());
        let catalog = opened.catalog;
        let four = catalog.select(&Collection::All, &Query::parse("rating:4"), Sort::default());
        let names: Vec<String> = four.iter().map(|&at| catalog.entries()[at].name()).collect();
        assert_eq!(names, ["a.jpg"], "b's sidecar took its stars off; the second open is cached");
    }
}

#[test]
fn remembered_looks_are_attached_on_open() {
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    photo(root.path(), "a.jpg");
    let first = opened(root.path(), cache.path());
    let content = first.catalog.entries()[0].facts.content;
    let mut looks = Looks::default();
    looks.extend([(content, sin_core::VisualHash::from_bits(42))]);
    looks.save(cache.path()).unwrap();
    let second = opened(root.path(), cache.path());
    assert_eq!(second.catalog.entries()[0].facts.visual.map(sin_core::VisualHash::bits), Some(42));
}

#[test]
fn a_cancelled_open_stops() {
    let root = tempfile::tempdir().unwrap();
    photo(root.path(), "a.jpg");
    let cancel = Cancel::default();
    cancel.request();
    assert!(open(root.path(), sin_library::Cached::default(), &cancel, &|_| {}).is_err());
}

#[test]
fn photos_in_added_folders_are_opened_by_their_full_path() {
    let (root, other, cache) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    photo(root.path(), "a.jpg");
    photo(other.path(), "2019/old.jpg");
    let old = other.path().join("2019/old.jpg");
    let rated = Edit::Rate(Rating::new(4).unwrap()).applied(&Meta::default());
    write_meta(root.path(), &old, &rated).unwrap();
    assert!(other.path().join("2019/old.jpg.xmp").is_file(), "the sidecar sits beside it");
    sin_library::folders::add(root.path(), other.path()).unwrap();
    let unplugged = tempfile::tempdir().unwrap();
    sin_library::folders::add(root.path(), unplugged.path()).unwrap();
    drop(unplugged);
    let opened = opened(root.path(), cache.path());
    let there: Vec<bool> = opened.folders.iter().map(|(_, there)| *there).collect();
    assert_eq!(there, [true, false], "a folder not there is still the library's");
    let paths: Vec<_> = opened.catalog.entries().iter().map(|e| e.path().to_path_buf()).collect();
    assert!(paths.contains(&Path::new("a.jpg").to_path_buf()) && paths.contains(&old));
    let four = opened.catalog.select(&Collection::All, &Query::parse("rating:4"), Sort::default());
    assert_eq!(opened.catalog.entries()[four[0]].path(), old);
}

#[test]
fn virtual_copies_come_back_from_their_sidecars_after_their_photo() {
    let (root, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    photo(root.path(), "2024/a.jpg");
    photo(other.path(), "b.jpg");
    let rated = Edit::Rate(Rating::new(2).unwrap()).applied(&Meta::default());
    write_meta_of(root.path(), Path::new("2024/a.jpg"), 3, &rated).unwrap();
    write_meta_of(root.path(), Path::new("2024/a.jpg"), 1, &Meta::default()).unwrap();
    let elsewhere = other.path().join("b.jpg");
    write_meta_of(root.path(), &elsewhere, 1, &rated).unwrap();
    fs::write(root.path().join("2024/gone.jpg.copy1.xmp"), "").unwrap();
    sin_library::folders::add(root.path(), other.path()).unwrap();
    let opened =
        open(root.path(), sin_library::Cached::default(), &Cancel::default(), &|_| {}).unwrap();
    let found: Vec<(String, u8)> =
        opened.catalog.entries().iter().map(|e| (e.name(), e.meta.rating.stars())).collect();
    let a = [("a.jpg".into(), 0), ("a.jpg (copy 1)".into(), 0), ("a.jpg (copy 3)".into(), 2)];
    assert!(found.windows(3).any(|three| three == a), "{found:?}");
    assert!(found.contains(&("b.jpg (copy 1)".into(), 2)), "{found:?}");
    assert_eq!(found.len(), 5, "no copy without its photo: {found:?}");
    let at = opened.catalog.find(Path::new("2024/a.jpg")).unwrap();
    assert_eq!(opened.catalog.entries()[at].copy, 0);
}
