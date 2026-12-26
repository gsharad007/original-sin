use std::cell::RefCell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sin_catalog::{Albums, Meta, Rating, Tag, xmp};

use super::*;
use crate::{load_albums, save_albums};

/// A sidecar with these stars and tag, changed `ago` seconds back.
fn sidecar(path: &Path, stars: u8, tag: &str, ago: u64) {
    let meta = Meta {
        rating: Rating::new(stars).expect("stars"),
        tags: Tag::parse(tag).into_iter().collect(),
        ..Meta::default()
    };
    fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    fs::write(path, xmp::write(None, &meta)).expect("sidecar");
    let when = sin_imaging::clock::now() - Duration::from_secs(ago);
    File::options().write(true).open(path).and_then(|f| f.set_modified(when)).expect("time");
}

/// Merges, binning by deleting and noting what was binned.
fn merge(root: &Path) -> (Merged, Vec<PathBuf>) {
    let binned = RefCell::new(Vec::new());
    let bin = |files: &[PathBuf]| {
        for file in files {
            drop(fs::remove_file(file));
        }
        binned.borrow_mut().extend(files.iter().cloned());
        Ok(())
    };
    (merge_conflicts(root, &bin), binned.into_inner())
}

fn stars_and_tags(path: &Path) -> (u8, Vec<String>) {
    let meta = xmp::read(&fs::read_to_string(path).expect("sidecar"));
    (meta.rating.stars(), meta.tags.iter().map(|tag| tag.as_str().to_owned()).collect())
}

#[test]
fn the_names_sync_services_give_their_copies_are_known() {
    let named = [
        ("a.jpg (Ann's conflicted copy 2026-01-02).xmp", Some("a.jpg.xmp")),
        ("a.jpg (conflicted copy 2026-01-02 101500).xmp", Some("a.jpg.xmp")),
        ("albums (Ann's Conflicted Copy).json", Some("albums.json")),
        ("a.jpg.sync-conflict-20260102-101500-ABCDEF7.xmp", Some("a.jpg.xmp")),
        ("albums.sync-conflict-20260102-101500-ABCDEF7.json", Some("albums.json")),
        ("a (1).xmp", None),
        ("a.jpg.xmp", None),
        ("noextension", None),
    ];
    for (name, original) in named {
        assert_eq!(original_name(name).as_deref(), original, "{name}");
    }
}

#[test]
fn a_sidecar_both_computers_changed_keeps_the_newer_stars_and_every_tag() {
    let root = tempfile::tempdir().expect("temp");
    let original = root.path().join("trip/a.jpg.xmp");
    let copy = root.path().join("trip/a.jpg (Ann's conflicted copy 2026-01-02).xmp");
    sidecar(&original, 3, "beach", 60);
    sidecar(&copy, 5, "family", 10);
    let (merged, binned) = merge(root.path());
    assert_eq!(merged, Merged { files: vec![original.clone()], failed: vec![] });
    assert_eq!(binned, std::slice::from_ref(&copy));
    assert_eq!(stars_and_tags(&original), (5, vec!["beach".to_owned(), "family".to_owned()]));
    sidecar(&copy, 1, "older", 600);
    drop(merge(root.path()));
    assert_eq!(stars_and_tags(&original).0, 5, "an older copy does not win");
}

#[test]
fn albums_and_the_added_folders_are_merged_line_by_line_or_member_by_member() {
    let root = tempfile::tempdir().expect("temp");
    let ours = root.path().join(".original-sin");
    let mut mine = Albums::default();
    mine.add("Trip", [Path::new("a.jpg")]);
    save_albums(root.path(), &mine).expect("albums");
    let mut theirs = Albums::default();
    theirs.add("Trip", [Path::new("b.jpg")]);
    fs::write(ours.join("albums.sync-conflict-20260102-1-X.json"), theirs.to_json()).expect("copy");
    fs::write(ours.join("folders.txt"), "/a\n/b\n").expect("folders");
    fs::write(ours.join("folders (conflicted copy).txt"), "/b\n/c\n").expect("copy");
    let (merged, binned) = merge(root.path());
    assert_eq!((merged.files.len(), binned.len()), (2, 2));
    assert_eq!(load_albums(root.path()).count("Trip"), 2);
    let folders = fs::read_to_string(ours.join("folders.txt")).expect("folders");
    let mut lines: Vec<&str> = folders.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["/a", "/b", "/c"]);
}

#[test]
fn photos_and_other_hidden_folders_are_left_and_a_lone_copy_takes_the_name() {
    let root = tempfile::tempdir().expect("temp");
    let photo = root.path().join("a (conflicted copy).jpg");
    fs::write(&photo, b"a photo").expect("photo");
    let kept = root.path().join(".stversions/b.jpg.sync-conflict-1-X.xmp");
    sidecar(&kept, 2, "kept", 5);
    let stray = root.path().join(".original-sin/notes (conflicted copy).txt");
    fs::create_dir_all(root.path().join(".original-sin")).expect("ours");
    fs::write(&stray, "not ours to merge").expect("stray");
    let lone = root.path().join("c.jpg.sync-conflict-1-X.xmp");
    sidecar(&lone, 4, "lone", 5);
    let (merged, binned) = merge(root.path());
    assert_eq!(merged.files, [root.path().join("c.jpg.xmp")]);
    assert!(binned.is_empty(), "a lone copy is renamed, not binned");
    assert!(photo.is_file() && kept.is_file() && stray.is_file() && !lone.exists());
    assert_eq!(stars_and_tags(&root.path().join("c.jpg.xmp")).0, 4);
}

#[test]
fn copies_in_added_folders_are_merged_and_a_refusing_bin_is_told() {
    let root = tempfile::tempdir().expect("temp");
    let added = tempfile::tempdir().expect("added");
    crate::folders::add(root.path(), added.path()).expect("added");
    let original = added.path().join("d.jpg.xmp");
    sidecar(&original, 1, "one", 60);
    sidecar(&added.path().join("d.jpg (conflicted copy).xmp"), 2, "two", 10);
    let refuse = |_: &[PathBuf]| Err("no bin here".to_owned());
    let merged = merge_conflicts(root.path(), &refuse);
    assert_eq!(merged.files, Vec::<PathBuf>::new());
    assert_eq!(merged.failed.len(), 1);
    assert!(merged.failed[0].ends_with("merged, but could not be put in the bin: no bin here"));
    assert_eq!(stars_and_tags(&original), (2, vec!["one".to_owned(), "two".to_owned()]));
}

/// The shared albums, as kept: "Trip" shared with one person.
fn shared(who: &str) -> String {
    let mut shares = sin_catalog::Shares::default();
    let people = std::collections::BTreeSet::from([who.to_owned()]);
    shares.set("Trip", sin_catalog::shares::Share::new(people, false));
    shares.to_json()
}

/// A library whose records share "Trip" with Ann, and its records folder.
fn sharing_with_ann() -> (tempfile::TempDir, std::path::PathBuf) {
    let root = tempfile::tempdir().expect("temp");
    let ours = root.path().join(".original-sin");
    fs::create_dir_all(&ours).expect("ours");
    fs::write(ours.join("shared.json"), shared("ann@example.com")).expect("shared");
    (root, ours)
}

#[test]
fn the_shared_albums_and_the_import_list_merge_and_an_unreadable_copy_is_told() {
    let (root, ours) = sharing_with_ann();
    fs::write(ours.join("shared (conflicted copy).json"), shared("bob@example.com")).expect("copy");
    fs::write(ours.join("imported.tsv"), "a\n").expect("list");
    fs::write(ours.join("imported.sync-conflict-1-X.tsv"), "b\n").expect("copy");
    let broken = root.path().join("d.jpg (conflicted copy).xmp");
    fs::write(root.path().join("d.jpg.xmp"), "<x/>").expect("sidecar");
    fs::write(&broken, [0xff, 0xfe, 0xfd]).expect("not text");
    let (merged, _) = merge(root.path());
    assert_eq!((merged.files.len(), merged.failed.len()), (2, 1));
    assert!(merged.failed[0].starts_with(&broken.display().to_string()));
    let trip = crate::load_shares(root.path()).get("Trip").map(|share| share.people.len());
    assert_eq!(trip, Some(2));
    assert_eq!(fs::read_to_string(ours.join("imported.tsv")).expect("list").lines().count(), 2);
}

#[test]
fn a_copy_of_the_records_that_cannot_be_read_leaves_both_as_they_are() {
    let (root, ours) = sharing_with_ann();
    let copy = ours.join("shared (conflicted copy).json");
    fs::write(&copy, "{\"albums\": {\"Trip\": {\"sent\": 7}}}").expect("not a record");
    fs::write(ours.join("albums.json"), "{ cut off").expect("not json");
    fs::write(ours.join("albums (conflicted copy).json"), "{}").expect("copy");
    let (merged, binned) = merge(root.path());
    assert_eq!((merged.files.len(), merged.failed.len(), binned.len()), (0, 2, 0));
    assert!(merged.failed.iter().all(|line| line.ends_with("both are left as they are")));
    let trip = crate::load_shares(root.path()).get("Trip").map(|share| share.people.len());
    assert_eq!(trip, Some(1), "the readable record is unchanged");
    assert!(copy.is_file(), "the copy stays to be merged by hand");
}

#[test]
fn a_damaged_sidecar_is_never_merged_away() {
    for (copy_is_damaged, ago) in [(true, 5), (false, 5), (true, 50), (false, 50)] {
        let root = tempfile::tempdir().expect("temp");
        let names = ["a.jpg.xmp", "a.jpg (conflicted copy).xmp"].map(|name| root.path().join(name));
        sidecar(&names[0], 3, "Rome", 20);
        sidecar(&names[1], 4, "Oslo", ago);
        fs::write(&names[usize::from(copy_is_damaged)], b"<x:xmpmeta><cut").expect("damaged");
        let before = names.each_ref().map(|name| fs::read(name).expect("read"));
        let outcome = merge_one(&names[1], &names[0], &|_| panic!("nothing is binned"));
        assert!(outcome.is_err_and(|why| why.contains("both are left as they are")));
        assert_eq!(names.each_ref().map(|name| fs::read(name).expect("read")), before);
    }
}
