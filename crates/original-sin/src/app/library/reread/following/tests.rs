use std::path::Path;

use sin_catalog::{Edit, Rating};

use super::super::tests::trip;
use super::*;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::testing::{entry, found, library};
use crate::app::library::{edit, load, viewer};

const WHEN: &str = "2024:03:01 10:00:00";

fn at(library: &Library, name: &str) -> usize {
    library.catalog.find(Path::new(name)).expect("there")
}

/// Reads the library again and finds these in it.
fn read(library: &mut Library, entries: Vec<Entry>) {
    drop(library.load(load::Msg::Reload));
    let found = Box::new(Ok(found(entries, vec![])));
    drop(library.load(load::Msg::Done("/lib".into(), found)));
}

/// Three stars for a photo.
fn stars(library: &mut Library, name: &str) {
    library.selected = [at(library, name)].into();
    let three = Edit::Rate(Rating::new(3).expect("three"));
    drop(library.edit(edit::Msg::Apply(three)));
}

/// What is there after another photo arrived, before the others.
fn arrived(library: &Library) -> Vec<Entry> {
    let there = library.catalog.entries().iter().cloned();
    std::iter::once(entry("0.jpg", WHEN)).chain(there).collect()
}

#[test]
fn the_photo_on_show_stays_as_it_was_when_others_arrive() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    let open = viewer::Msg::Open(at(&library, "b.jpg"));
    drop(library.answer(open.into()));
    drop(library.answer(Retouch::Panel(true).into()));
    drop(library.answer(Retouch::SpotSize(7).into()));
    let compared = at(&library, "c.jpg");
    if let Some(viewer) = &mut library.viewer {
        (viewer.pan, viewer.compare) = ((3.0, 4.0), vec![compared]);
    }
    library.retouch.chosen = Some(0);
    let entries = arrived(&library);
    read(&mut library, entries);
    let viewer = library.viewer.clone().expect("open");
    let (b, c) = (at(&library, "b.jpg"), at(&library, "c.jpg"));
    assert_eq!((viewer.at, viewer.pan, viewer.compare), (b, (3.0, 4.0), vec![c]));
    assert_eq!(library.retouch.chosen, Some(0), "what was half done goes on");
}

#[test]
fn a_photo_written_over_stays_on_show_but_not_what_was_half_done_to_it() {
    let mut library = library(&["a.jpg"]);
    drop(library.answer(viewer::Msg::Open(0).into()));
    library.retouch.chosen = Some(0);
    let mut other = entry("a.jpg", WHEN);
    other.facts.content = sin_core::ContentHash::from_bytes([9; 32]);
    read(&mut library, vec![other]);
    assert_eq!((library.viewer.is_some(), library.retouch.chosen), (true, None));
    library.retouch.chosen = Some(0);
    read(&mut library, vec![entry("b.jpg", WHEN)]);
    assert_eq!((library.viewer.is_none(), library.retouch.chosen), (true, None), "it is gone");
}

#[test]
fn a_change_can_still_be_undone_once_photos_arrived() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    stars(&mut library, "a.jpg");
    let entries = arrived(&library);
    read(&mut library, entries);
    assert!(library.history.can_undo());
    let commands = library.undo();
    let stars = |name| library.catalog.get(at(&library, name)).map(|e| e.meta.rating.stars());
    assert_eq!((stars("a.jpg"), stars("0.jpg")), (Some(0), Some(0)));
    assert!(!commands.is_empty(), "it is saved");
}

#[test]
fn what_another_program_said_since_is_not_undone() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    stars(&mut library, "a.jpg");
    let mut entries = arrived(&library);
    for entry in &mut entries {
        entry.meta.caption = Some("Elsewhere".into());
    }
    read(&mut library, entries);
    assert!(!library.history.can_undo());
}

#[test]
fn a_change_to_albums_can_be_undone_while_they_are_as_they_were() {
    let mut library = library(&["a.jpg"]);
    trip(&mut library);
    let mut read = library.catalog.clone();
    library.keep_steps(&read);
    assert!(library.history.can_undo());
    read.albums.add("Elsewhere", [Path::new("a.jpg")]);
    library.keep_steps(&read);
    assert!(!library.history.can_undo());
}
