use std::fs;
use std::path::PathBuf;

use sin_catalog::{Edit, Face, Meta, Rating};
use sin_core::{Action, Decisions, Layout, Plan};
use sin_engine::{Cancel, Rewritten, ScanOptions, Thoroughness, absolve, choose_roots, scan};
use tempfile::TempDir;

use super::*;
use crate::read_meta;

fn library(photos: &[&str]) -> TempDir {
    let root = tempfile::tempdir().expect("temp");
    for photo in photos {
        put(root.path(), photo, photo.as_bytes());
    }
    root
}

fn put(root: &Path, name: &str, bytes: &[u8]) {
    let file = root.join(name);
    fs::create_dir_all(file.parent().expect("a folder")).expect("mkdir");
    fs::write(file, bytes).expect("write");
}

fn gains(of: &[(&str, Extras)]) -> Gains {
    of.iter().map(|(path, extras)| (PathBuf::from(path), extras.clone())).collect()
}

#[test]
fn what_is_kept_joins_what_was_there() {
    let root = library(&["a.jpg", "b.jpg"]);
    let area = sin_catalog::Area::from_fractions(0.5, 0.5, 0.1, 0.1);
    let mut before = Meta { people: vec![Face { name: "Ann".into(), area }], ..Meta::default() };
    Edit::Rate(Rating::new(4).expect("stars")).apply(&mut before);
    write_meta(root.path(), Path::new("a.jpg"), &before).expect("write");
    let mut albums = Albums::default();
    albums.add("Paris", [Path::new("b.jpg")]);
    save_albums(root.path(), &albums).expect("albums");
    let more = gains(&[("a.jpg", Extras::new(true, ["ann", "Bo"], ["Paris", "Rome"]))]);
    keep(root.path(), &more).expect("kept");
    let after = read_meta(root.path(), Path::new("a.jpg"));
    assert!(after.favorite && after.rating.stars() == 4);
    let named: Vec<_> = after.people.iter().map(|face| (&*face.name, face.area)).collect();
    assert_eq!(named, [("Ann", area), ("Bo", None)], "the face marked stays the only Ann");
    let albums = load_albums(root.path());
    assert_eq!((albums.count("Paris"), albums.count("Rome")), (2, 1));
    let sidecar = fs::read(root.path().join("a.jpg.xmp")).expect("sidecar");
    keep(root.path(), &more).expect("kept again");
    assert_eq!(fs::read(root.path().join("a.jpg.xmp")).expect("sidecar"), sidecar);
}

#[test]
fn what_a_photo_says_of_itself_is_not_lost_to_its_first_sidecar() {
    let photo = crate::sidecar::tests::saying();
    let root = library(&[]);
    put(root.path(), "a.jpg", &photo);
    keep(root.path(), &gains(&[("a.jpg", Extras::new(true, [], []))])).expect("kept");
    let after = read_meta(root.path(), Path::new("a.jpg"));
    assert_eq!((after.rating.stars(), after.favorite), (3, true));
    assert_eq!(fs::read(root.path().join("a.jpg")).expect("photo"), photo, "left as it was");
}

#[test]
fn what_cannot_be_kept_is_told_and_the_rest_is_kept() {
    let root = library(&["a.jpg"]);
    let starred = || Extras::new(true, [], []);
    let one = keep(root.path(), &gains(&[("a.jpg", starred()), ("gone.jpg", starred())]));
    assert_eq!(one, Err("gone.jpg: the photo is gone".to_owned()));
    assert!(read_meta(root.path(), Path::new("a.jpg")).favorite);
    put(root.path(), ".original-sin/albums.json", b"damaged");
    let gone = Extras::new(true, [], ["Paris"]);
    let more = gains(&[("gone.jpg", gone.clone()), ("lost.jpg", gone)]);
    let both = keep(root.path(), &more).expect_err("neither");
    assert!(both.starts_with("albums: ") && both.contains("2 photos, such as gone.jpg"), "{both}");
    let file = root.path().join(".original-sin/albums.json");
    assert_eq!(fs::read(file).expect("albums"), b"damaged", "never written over");
}

/// Compares the Takeout with the library, and says what importing it would
/// add, with the copies to make.
fn compared(library: &Path, takeout: &Path) -> (Vec<Action>, Gains) {
    let roots = choose_roots(library, takeout).expect("roots");
    let options = ScanOptions::new(Thoroughness::Quick);
    let mut scan = scan(&roots, &options, &Cancel::default(), &|_| {}).expect("scanned");
    scan.keepsakes.known = known(library, &scan);
    let judgements = scan.judgements.clone();
    let plan = Plan::new(&scan.library, &scan.takeout, judgements.clone(), Layout::YearDay);
    let actions = plan.actions(&Decisions::new());
    let gains = scan.keepsakes.gains(&judgements, &actions);
    (actions, gains)
}

fn copy(library: &Path, takeout: &Path, actions: &[Action]) {
    let roots = choose_roots(library, takeout).expect("roots");
    let jobs: Vec<_> = actions
        .iter()
        .filter_map(|action| if let Action::Copy(job) = action { Some(job.clone()) } else { None })
        .collect();
    let rewritten = Rewritten::default();
    let outcomes = absolve(&roots, (&jobs, &rewritten), &Cancel::default(), &|_| {});
    assert!(outcomes.iter().all(|outcome| outcome.result.is_ok()));
}

#[test]
fn a_takeout_brings_its_albums_people_and_favourites_once() {
    let takeout = tempfile::tempdir().expect("temp");
    let files: [(&str, &[u8]); 5] = [
        ("Photos from 2024/old.jpg", b"old.jpg"),
        ("Photos from 2024/old.jpg.json", br#"{"people":[{"name":"Ann"}]}"#),
        ("Paris/new.jpg", b"new"),
        ("Paris/new.jpg.json", br#"{"favorited":true}"#),
        ("Paris/metadata.json", br#"{"title":"Paris","access":""}"#),
    ];
    for (name, bytes) in files {
        put(takeout.path(), name, bytes);
    }
    put(takeout.path(), "Paris/old.jpg", b"old.jpg");
    let root = library(&["old.jpg"]);
    let (actions, gains) = compared(root.path(), takeout.path());
    let old = gains.get(Path::new("old.jpg"));
    assert_eq!(old, Some(&Extras::new(false, ["Ann"], ["Paris"])), "one already there gains too");
    copy(root.path(), takeout.path(), &actions);
    keep(root.path(), &gains).expect("kept");
    assert_eq!(load_albums(root.path()).count("Paris"), 2);
    let (_, again) = compared(root.path(), takeout.path());
    assert!(again.is_empty(), "nothing is left to bring: {again:?}");
}

#[test]
fn a_folder_that_tells_of_nothing_asks_nothing_of_the_library() {
    let (root, other) = (library(&["a.jpg"]), library(&["a.jpg"]));
    let (_, gains) = compared(root.path(), other.path());
    assert!(gains.is_empty());
}
