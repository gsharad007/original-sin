use std::path::Path;

use sin_core::Extras;

use super::*;
use crate::app::library::load;
use crate::app::library::testing::{self, entry, library};

/// A favourite with Ann on it in the album Paris, for each of these photos.
fn gains(photos: &[&str]) -> Gains {
    let extras = Extras::new(true, ["Ann"], ["Paris"]);
    photos.iter().map(|photo| (PathBuf::from(photo), extras.clone())).collect()
}

/// Whether the photo shows as [`gains`] says it is.
fn has_gained(library: &Library, photo: &str) -> bool {
    let photo = Path::new(photo);
    let entry = library.catalog.find(photo).and_then(|at| library.catalog.get(at));
    entry.is_some_and(|entry| entry.meta.favorite && entry.meta.has_person("Ann"))
        && library.catalog.albums.contains("Paris", photo)
}

fn read(library: &mut Library, names: &[&str]) -> Vec<Cmd> {
    let entries = names.iter().map(|name| entry(name, "2024:01:01 00:00:00")).collect();
    let found = testing::found(entries, vec![]);
    library.on(load::Msg::Done("/lib".into(), Box::new(Ok(found))).into())
}

#[test]
fn an_open_library_shows_what_an_import_brought_before_it_is_read_again() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    let brought = gains(&["a.jpg", "new.jpg"]);
    let keep = library.gained("/lib".into(), brought.clone());
    assert_eq!(keep, Cmd::KeepGains { root: "/lib".into(), gains: brought });
    assert!(has_gained(&library, "a.jpg") && !has_gained(&library, "b.jpg"));
    assert_eq!(library.catalog.albums.count("Paris"), 2, "the new photo's place is kept");
}

#[test]
fn a_reading_that_missed_it_loses_nothing_and_is_done_again() {
    let mut library = library(&["a.jpg"]);
    drop(library.load(load::Msg::Reload));
    drop(library.gained("/lib".into(), gains(&["a.jpg"])));
    let after = read(&mut library, &["a.jpg"]);
    assert!(has_gained(&library, "a.jpg"));
    assert!(after.contains(&Cmd::Open { root: "/lib".into(), again: false }));
}

#[test]
fn a_library_still_opening_is_read_again_rather_than_guessed_at() {
    let mut library = Library::default();
    drop(library.load(load::Msg::Open("/lib".into())));
    drop(library.gained("/lib".into(), gains(&["a.jpg"])));
    assert!(library.noticed && library.catalog.albums.count("Paris") == 0);
}

#[test]
fn another_library_is_left_alone() {
    let mut library = library(&["a.jpg"]);
    let keep = library.gained("/other".into(), gains(&["a.jpg"]));
    assert!(matches!(keep, Cmd::KeepGains { root, .. } if root == Path::new("/other")));
    assert!(!has_gained(&library, "a.jpg") && !library.noticed);
}
