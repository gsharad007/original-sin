use std::path::Path;

use sin_catalog::shares::Share;
use sin_catalog::{Edit, Entry, Rating};

use super::*;
use crate::app::library::testing::{choosing, entry, found};
use crate::app::library::{Cmd, Field, edit, load, organise};

/// Reads the library again and finds these photos in it, with `meanwhile`
/// done between the asking and the answer.
fn read_again(library: &mut Library, names: &[&str], meanwhile: impl FnOnce(&mut Library)) {
    assert_eq!(library.load(load::Msg::Reload), [Cmd::Open { root: "/lib".into(), again: false }]);
    meanwhile(library);
    let entries = names.iter().map(|name| entry(name, "2024:03:01 10:00:00")).collect();
    let read = found(entries, vec![]).readied();
    drop(library.load(load::Msg::Done("/lib".into(), Box::new(Ok(read)))));
    assert_eq!(library.overview, library.catalog.overview(), "counted with what was said since");
}

fn named(library: &Library, at: usize) -> Option<String> {
    library.catalog.get(at).map(Entry::name)
}

fn of<'a>(library: &'a Library, name: &str) -> &'a Meta {
    let at = library.catalog.find(Path::new(name)).expect("a photo");
    &library.catalog.get(at).expect("a photo").meta
}

/// The photos chosen put in an album called Trip.
pub(super) fn trip(library: &mut Library) {
    drop(library.edit(edit::Msg::Draft(Field::Album, "Trip".into())));
    drop(library.edit(edit::Msg::Commit(Field::Album)));
}

/// Five stars for the photos chosen.
pub(super) fn stars(library: &mut Library) {
    let five = Edit::Rate(Rating::new(5).expect("five"));
    drop(library.edit(edit::Msg::Apply(five)));
}

#[test]
fn the_photos_chosen_stay_chosen_when_another_leaves() {
    let mut library = choosing(&["a.jpg", "b.jpg", "c.jpg"], &["c.jpg"]);
    library.focus = library.catalog.find(Path::new("c.jpg"));
    library.anchor = library.focus;
    drop(library.organise(organise::Msg::Rename));
    read_again(&mut library, &["b.jpg", "c.jpg"], |_| {});
    let chosen: Vec<Option<String>> =
        library.selected.iter().map(|&at| named(&library, at)).collect();
    assert_eq!(chosen, [Some("c.jpg".to_owned())]);
    let c = library.catalog.find(Path::new("c.jpg"));
    assert_eq!((library.focus, library.anchor), (c, c));
    let renaming = library.organising.renaming.as_ref().map(|renaming| renaming.photos.clone());
    assert_eq!(renaming, Some(c.into_iter().collect()));
}

#[test]
fn photos_that_left_are_no_longer_chosen() {
    let mut library = choosing(&["a.jpg", "b.jpg"], &["b.jpg"]);
    library.focus = library.catalog.find(Path::new("b.jpg"));
    drop(library.organise(organise::Msg::Rename));
    read_again(&mut library, &["a.jpg"], |_| {});
    assert!(library.selected.is_empty() && library.organising.renaming.is_none());
    assert_eq!(library.focus.and_then(|at| named(&library, at)).as_deref(), Some("a.jpg"));
}

#[test]
fn what_is_said_while_the_library_is_read_stays_said() {
    let mut library = choosing(&["a.jpg", "b.jpg"], &["a.jpg"]);
    stars(&mut library);
    read_again(&mut library, &["a.jpg", "b.jpg", "c.jpg"], |library| {
        library.selected = library.catalog.find(Path::new("b.jpg")).into_iter().collect();
        stars(library);
        drop(library.organise(organise::Msg::VirtualCopy));
        trip(library);
        library.shares.set("Trip", Share::default());
        library.changing([Change::Shares]);
    });
    assert_eq!(of(&library, "b.jpg").rating.stars(), 5);
    let copy = library.catalog.find_copy(Path::new("b.jpg"), 1).expect("the copy made");
    assert_eq!(library.catalog.get(copy).map(|copy| copy.meta.rating.stars()), Some(5));
    assert_eq!(library.catalog.albums.count("Trip"), 1);
    assert!(library.shares.get("Trip").is_some());
    assert_eq!(of(&library, "a.jpg").rating.stars(), 0, "said before, so read from its sidecar");
}

#[test]
fn a_caption_half_typed_stays_and_an_untouched_field_follows_its_photo() {
    let mut library = choosing(&["a.jpg"], &[]);
    let typing = |library: &mut Library| {
        drop(library.edit(edit::Msg::Draft(Field::Caption, "At the".into())));
    };
    read_again(&mut library, &["a.jpg"], typing);
    assert_eq!(library.draft(Field::Caption), "At the");
    drop(library.edit(edit::Msg::Commit(Field::Caption)));
    assert_eq!(library.load(load::Msg::Reload), [Cmd::Open { root: "/lib".into(), again: false }]);
    let mut elsewhere = entry("a.jpg", "2024:03:01 10:00:00");
    elsewhere.meta.caption = Some("At the lake".into());
    let read = Box::new(Ok(found(vec![elsewhere], vec![])));
    drop(library.load(load::Msg::Done("/lib".into(), read)));
    assert_eq!(library.draft(Field::Caption), "At the lake", "changed by another program");
}
