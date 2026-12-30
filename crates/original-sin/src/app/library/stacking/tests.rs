use std::path::Path;

use sin_catalog::{Adjust, Develop, Edit, Entry, Rating, Rotation};
use sin_core::LocalSecond;
use sin_library::organise::Job;

use crate::app::library::testing::entry;
use crate::app::library::{Field, Library, Msg, Viewer, browse, edit, organise, viewer};

/// A RAW+JPEG pair that is also a Live Photo, and a photo on its own.
fn library() -> Library {
    let names = ["trip/img_1.jpg", "trip/img_1.cr3", "trip/img_1.mov", "trip/img_2.jpg"];
    let entries = names.iter().map(|name| entry(name, "2024:03:01 10:00:00")).collect();
    crate::app::library::testing::opened(entries)
}

fn at(library: &Library, name: &str) -> usize {
    library.catalog.find(Path::new(&format!("trip/{name}"))).expect(name)
}

fn names(library: &Library, photos: &[usize]) -> Vec<String> {
    let mut names: Vec<String> =
        photos.iter().filter_map(|&at| library.catalog.get(at)).map(Entry::name).collect();
    names.sort();
    names
}

fn send(library: &mut Library, msg: impl Into<Msg>) {
    drop(library.on(msg.into()));
}

fn stars(library: &Library, name: &str) -> u8 {
    library.catalog.get(at(library, name)).map_or(9, |entry| entry.meta.rating.stars())
}

fn turns(library: &Library, name: &str) -> u8 {
    library.catalog.get(at(library, name)).map_or(9, |entry| entry.meta.rotation.turns())
}

fn develop(library: &Library, name: &str) -> Develop {
    library
        .catalog
        .get(at(library, name))
        .map(|entry| entry.meta.develop.clone())
        .unwrap_or_default()
}

#[test]
fn a_stack_shows_once_until_its_files_are_shown_apart() {
    let mut library = library();
    assert_eq!(library.catalog.stacks().len(), 1);
    assert_eq!(names(&library, &library.shown), ["img_1.jpg", "img_2.jpg"]);
    send(&mut library, browse::Msg::SeparatePairs(true));
    assert_eq!(library.shown.len(), 4);
    let cover = at(&library, "img_1.jpg");
    assert_eq!(library.with_partners(vec![cover], false), [cover], "apart, nothing is shared");
    send(&mut library, browse::Msg::SeparatePairs(false));
    assert_eq!(library.shown.len(), 2);
}

#[test]
fn stars_and_turns_reach_the_stack_but_edits_to_the_picture_do_not() {
    let mut library = library();
    library.focus = Some(at(&library, "img_1.jpg"));
    send(&mut library, edit::Msg::Apply(Edit::Rate(Rating::new(4).expect("stars"))));
    let all = ["img_1.jpg", "img_1.cr3", "img_1.mov"].map(|name| stars(&library, name));
    assert_eq!((all, stars(&library, "img_2.jpg")), ([4, 4, 4], 0));
    send(&mut library, edit::Msg::Apply(Edit::Rotate(Rotation::quarter_turns(1))));
    let all = ["img_1.jpg", "img_1.cr3", "img_1.mov"].map(|name| turns(&library, name));
    assert_eq!(all, [1, 1, 0], "a Live Photo's video keeps its own turn");
    send(&mut library, edit::Msg::Apply(Edit::Develop(Adjust::Straighten(5))));
    assert_ne!(develop(&library, "img_1.jpg"), Develop::default());
    assert_eq!(develop(&library, "img_1.cr3"), Develop::default(), "the RAW is edited apart");
    send(&mut library, edit::Msg::Undo);
    send(&mut library, edit::Msg::Undo);
    assert_eq!([turns(&library, "img_1.jpg"), turns(&library, "img_1.cr3")], [0, 0]);
}

#[test]
fn shown_apart_an_edit_reaches_only_its_own_file() {
    let mut library = library();
    send(&mut library, browse::Msg::SeparatePairs(true));
    library.focus = Some(at(&library, "img_1.jpg"));
    send(&mut library, edit::Msg::Apply(Edit::Rate(Rating::new(2).expect("stars"))));
    assert_eq!([stars(&library, "img_1.jpg"), stars(&library, "img_1.cr3")], [2, 0]);
}

#[test]
fn a_date_shift_moves_the_whole_stack() {
    let mut library = library();
    library.focus = Some(at(&library, "img_1.jpg"));
    send(&mut library, edit::Msg::Draft(Field::Shift, "+1d".into()));
    send(&mut library, edit::Msg::Commit(Field::Shift));
    let day = |name: &str| library.catalog.get(at(&library, name)).and_then(Entry::local);
    let moved =
        ["img_1.jpg", "img_1.cr3", "img_1.mov"].map(|name| day(name).map(LocalSecond::unix));
    assert!(
        moved.iter().all(|&t| t == moved[0]) && moved[0] != day("img_2.jpg").map(LocalSecond::unix)
    );
}

#[test]
fn the_viewer_shows_a_partner_in_place_and_comes_back_to_its_cover() {
    let mut library = library();
    let (cover, raw, live) =
        (at(&library, "img_1.jpg"), at(&library, "img_1.cr3"), at(&library, "img_1.mov"));
    send(&mut library, viewer::Msg::Open(cover));
    send(&mut library, viewer::Msg::Partner(raw));
    assert_eq!((library.current(), library.shown_for(raw)), (Some(raw), cover));
    let other = at(&library, "img_2.jpg");
    send(&mut library, viewer::Msg::Partner(other));
    assert_eq!(library.current(), Some(raw), "only a file of the same stack");
    send(&mut library, viewer::Msg::Partner(live));
    send(&mut library, viewer::Msg::Close);
    assert_eq!((library.focus, library.selected.clone()), (Some(cover), [cover].into()));
}

#[test]
fn stepping_comparing_and_slideshows_go_on_from_the_partners_cover() {
    let mut library = library();
    let (cover, raw) = (at(&library, "img_1.jpg"), at(&library, "img_1.cr3"));
    if library.neighbour(cover, 1) == Some(cover) {
        send(&mut library, browse::Msg::Reverse);
    }
    let next = library.neighbour(cover, 1).expect("another photo");
    library.viewer = Some(Viewer::new(raw));
    send(&mut library, viewer::Msg::Compare);
    assert_eq!(library.viewer.as_ref().map(|v| v.compare.clone()), Some(vec![next]));
    send(&mut library, viewer::Msg::Compare);
    send(&mut library, viewer::Msg::Slideshow { now: 0.0, interval: 4.0 });
    send(&mut library, viewer::Msg::Advance(5.0));
    assert_eq!(library.current(), Some(next));
    library.viewer = Some(Viewer::new(raw));
    send(&mut library, viewer::Msg::Step(1));
    assert_eq!(library.current(), Some(next));
}

#[test]
fn binning_and_renaming_take_the_whole_stack() {
    let mut library = library();
    library.focus = Some(at(&library, "img_1.jpg"));
    send(&mut library, organise::Msg::Trash);
    let job = library.organising.ask.clone().map(|ask| ask.job);
    let Some(organise::Asked::Files(Job::Trash(paths))) = job else {
        panic!("asked to bin: {job:?}")
    };
    assert_eq!(paths.len(), 3);
    send(&mut library, organise::Msg::Cancel);
    send(&mut library, organise::Msg::Rename);
    send(&mut library, organise::Msg::Template("beach".into()));
    let names = library.organising.renaming.take().expect("open").names;
    let mut renamed: Vec<_> = names.into_iter().map(|(_, to)| to).collect();
    renamed.sort();
    let trip = Path::new("trip");
    assert_eq!(renamed, ["beach.cr3", "beach.jpg", "beach.mov"].map(|name| trip.join(name)));
}
