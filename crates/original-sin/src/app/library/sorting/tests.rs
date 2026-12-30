use std::path::{Path, PathBuf};

use sin_catalog::{Albums, Catalog};
use sin_library::organise::Job;

use super::*;
use crate::app::library::testing::{entry, library, read};

fn at(library: &Library, name: &str) -> usize {
    library.catalog.find(Path::new(name)).expect(name)
}

fn flag(library: &Library, name: &str) -> (Flag, bool) {
    library.catalog.get(at(library, name)).map(|e| (e.meta.flag, e.meta.favorite)).expect(name)
}

fn on_screen(library: &Library) -> Option<String> {
    let at = library.viewer.as_ref()?.at;
    library.catalog.get(at).map(Entry::name)
}

/// Four photos shown newest first, a to dddd, the second picked before:
/// their sizes are their names' lengths.
fn four() -> Library {
    let mut library = library(&["dddd.jpg", "ccc.jpg", "bb.jpg", "a.jpg"]);
    let picked = at(&library, "bb.jpg");
    drop(library.catalog.apply(&[picked], &Edit::Flag(Flag::Picked)));
    library
}

/// Starts sorting through, and makes these choices in turn.
fn sort(library: &mut Library, choices: &[Choice]) {
    drop(library.sort_through(Msg::Start));
    for choice in choices {
        drop(library.sort_through(Msg::Choose(*choice)));
    }
}

#[test]
fn sorting_goes_on_as_photos_come_and_go() {
    let mut library = four();
    sort(&mut library, &[Choice::Bin]);
    let there = || library.catalog.entries().iter().cloned();
    let more = std::iter::once(entry("0.jpg", "2024:01:01 00:00:00")).chain(there()).collect();
    let fewer = there().filter(|entry| entry.name() != "ccc.jpg").collect();
    read(&mut library, more);
    assert_eq!(on_screen(&library).as_deref(), Some("ccc.jpg"));
    let sorting = library.sorting.clone().expect("still sorting");
    assert_eq!((sorting.done(), sorting.photos.len()), (1, 3), "the new one is not among them");
    read(&mut library, fewer);
    assert_eq!(on_screen(&library).as_deref(), Some("dddd.jpg"), "the next, as that one went");
    drop(library.sort_through(Msg::Back));
    assert_eq!(
        (on_screen(&library).as_deref(), flag(&library, "a.jpg").0),
        (Some("a.jpg"), Flag::Unflagged)
    );
    read(&mut library, vec![entry("other.jpg", "2024:01:01 00:00:00")]);
    assert!(library.sorting.is_none() && library.viewer.is_none());
}

#[test]
fn each_choice_moves_on_and_binning_tells_the_space_it_frees() {
    let mut library = four();
    drop(library.sort_through(Msg::Start));
    assert_eq!(on_screen(&library).as_deref(), Some("a.jpg"), "picked photos are sorted already");
    let commands = library.sort_through(Msg::Choose(Choice::Bin));
    assert!(matches!(commands.first(), Some(Cmd::Write { .. })), "{commands:?}");
    assert_eq!(flag(&library, "a.jpg"), (Flag::Rejected, false));
    assert_eq!(on_screen(&library).as_deref(), Some("ccc.jpg"));
    assert_eq!(library.sorting_frees(), 5);
    drop(library.sort_through(Msg::Choose(Choice::Favourite)));
    assert_eq!(flag(&library, "ccc.jpg"), (Flag::Picked, true));
    drop(library.sort_through(Msg::Choose(Choice::Keep)));
    assert_eq!(flag(&library, "dddd.jpg"), (Flag::Picked, false));
    assert!(library.viewer.is_none(), "once none are left, what was sorted is shown");
    let sorting = library.sorting.clone().expect("what was sorted");
    let counts = [Choice::Keep, Choice::Favourite, Choice::Bin].map(|c| sorting.count(c));
    assert_eq!((sorting.done(), counts), (3, [1, 1, 1]));
    assert_eq!((library.sorting_binned(), library.sorting_frees()), (1, 5));
}

#[test]
fn going_back_puts_the_photo_as_it_was_and_shows_it_again() {
    let mut library = four();
    sort(&mut library, &[Choice::Bin, Choice::Keep, Choice::Favourite]);
    assert!(library.viewer.is_none());
    drop(library.sort_through(Msg::Back));
    assert_eq!(on_screen(&library).as_deref(), Some("dddd.jpg"));
    assert_eq!(flag(&library, "dddd.jpg"), (Flag::Unflagged, false));
    drop(library.sort_through(Msg::Back));
    drop(library.sort_through(Msg::Back));
    assert_eq!(on_screen(&library).as_deref(), Some("a.jpg"));
    assert_eq!((flag(&library, "a.jpg"), library.sorting_frees()), ((Flag::Unflagged, false), 0));
    let undone = library.sort_through(Msg::Back);
    assert!(undone.is_empty(), "nothing before the first photo");
    drop(library.edit(super::super::edit::Msg::Undo));
    assert_eq!(flag(&library, "a.jpg"), (Flag::Rejected, false), "going back can be undone");
}

#[test]
fn only_the_chosen_photos_are_sorted_and_sorting_again_starts_where_it_left_off() {
    let mut library = four();
    library.selected = [at(&library, "ccc.jpg"), at(&library, "dddd.jpg")].into();
    drop(library.sort_through(Msg::Start));
    assert_eq!(library.sorting.as_ref().map(|s| s.photos.len()), Some(2));
    drop(library.sort_through(Msg::Choose(Choice::Keep)));
    drop(library.sort_through(Msg::Stop));
    drop(library.sort_through(Msg::Close));
    library.selected.clear();
    drop(library.sort_through(Msg::Start));
    let left: Vec<usize> = library.sorting.as_ref().map(|s| s.photos.clone()).unwrap_or_default();
    assert_eq!(left, [at(&library, "a.jpg"), at(&library, "dddd.jpg")]);
    drop(library.sort_through(Msg::Choose(Choice::Keep)));
    drop(library.sort_through(Msg::Choose(Choice::Keep)));
    drop(library.sort_through(Msg::Close));
    drop(library.sort_through(Msg::Start));
    assert!(library.sorting.is_none() && library.viewer.is_none());
    let notice = library.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Every photo here is picked or rejected already."), "{notice}");
}

#[test]
fn stopping_shows_what_was_sorted_if_anything_was() {
    let mut library = four();
    drop(library.sort_through(Msg::Start));
    drop(library.sort_through(Msg::Stop));
    assert!(library.sorting.is_none() && library.viewer.is_none());
    sort(&mut library, &[Choice::Bin]);
    drop(library.sort_through(Msg::Stop));
    let there = library.catalog.entries().to_vec();
    read(&mut library, there);
    assert!(library.viewer.is_none(), "stopped, also once the library is read again");
    assert_eq!(library.sorting.as_ref().map(Sorting::done), Some(1));
    drop(library.sort_through(Msg::Resume));
    assert_eq!(on_screen(&library).as_deref(), Some("ccc.jpg"), "going on where it stopped");
    assert_eq!(library.sorting.as_ref().map(Sorting::done), Some(1));
    drop(library.sort_through(Msg::Stop));
    drop(library.sort_through(Msg::ShowBinned));
    assert!(library.sorting.is_none());
    assert_eq!(library.collection, Collection::Rejected);
    assert_eq!(library.shown, [at(&library, "a.jpg")]);
}

#[test]
fn binned_photos_go_to_the_trash_only_when_asked_and_still_rejected() {
    let mut library = four();
    sort(&mut library, &[Choice::Bin, Choice::Bin]);
    let ccc = at(&library, "ccc.jpg");
    drop(library.catalog.apply(&[ccc], &Edit::Flag(Flag::Unflagged)));
    drop(library.sort_through(Msg::Stop));
    assert_eq!((library.sorting_binned(), library.sorting_frees()), (1, 5));
    assert!(library.sort_through(Msg::Trash).is_empty(), "the trash asks first");
    assert!(library.sorting.is_none());
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!(ask.question, "Move a.jpg to the trash?");
    let bin = Job::Trash(vec![PathBuf::from("a.jpg")]);
    assert_eq!(ask.job, organise::Asked::Files(bin));
}

#[test]
fn a_raw_and_its_jpeg_are_sorted_and_counted_together() {
    let names = [
        ("trip/img_1.jpg", "2024:03:02 10:00:00"),
        ("trip/img_1.cr3", "2024:03:02 10:00:00"),
        ("trip/img_2.jpg", "2024:03:01 10:00:00"),
    ];
    let entries = names.iter().map(|(name, when)| entry(name, when)).collect();
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    library.adopt(Catalog::new(entries, Albums::default()), None);
    assert_eq!(library.shown.len(), 2, "the pair shows as one photo");
    sort(&mut library, &[Choice::Bin]);
    assert_eq!(flag(&library, "trip/img_1.cr3"), (Flag::Rejected, false));
    assert_eq!(library.sorting_frees(), 14 + 14);
    drop(library.sort_through(Msg::Back));
    assert_eq!(flag(&library, "trip/img_1.cr3"), (Flag::Unflagged, false));
}
