use std::path::{Path, PathBuf};

use sin_catalog::{Edit, Rating, Rotation};

use crate::app::library::testing::library;
use crate::app::library::writeback::Details;
use crate::app::library::{Cmd, Library, Msg, edit, writeback};

fn at(library: &Library, name: &str) -> usize {
    library.catalog.find(Path::new(name)).expect(name)
}

/// The photos each `WriteInto` asks to write into, by name.
fn written(commands: &[Cmd]) -> Vec<PathBuf> {
    let items = commands.iter().filter_map(|command| match command {
        Cmd::WriteInto { items, .. } => Some(items),
        _ => None,
    });
    items.flatten().map(|(path, _, _)| path.clone()).collect()
}

fn choose(library: &mut Library, names: &[&str]) {
    library.selected = names.iter().map(|name| at(library, name)).collect();
}

fn rate(library: &mut Library, stars: u8) -> Vec<Cmd> {
    let stars = Rating::new(stars).expect("stars");
    library.on(edit::Msg::Apply(Edit::Rate(stars)).into())
}

#[test]
fn edits_write_into_photos_but_not_raw_files_or_videos_once_switched_on() {
    let mut library = library(&["a.jpg", "b.PNG", "c.cr2", "d.mov"]);
    choose(&mut library, &["a.jpg", "b.PNG", "c.cr2", "d.mov"]);
    assert_eq!(written(&rate(&mut library, 1)), Vec::<PathBuf>::new(), "off by default");
    drop(library.on(Msg::from(writeback::Msg::Switch(true))));
    assert!(library.write_back.in_photos());
    let commands = rate(&mut library, 3);
    let mut names = written(&commands);
    names.sort();
    assert_eq!(names, [PathBuf::from("a.jpg"), PathBuf::from("b.PNG")]);
    let content = library.catalog.get(at(&library, "a.jpg")).map(|entry| entry.facts.content);
    let first = commands.iter().find_map(|command| match command {
        Cmd::WriteInto { root, items } => Some((root.clone(), items[0].1, items[0].2.rating)),
        _ => None,
    });
    let stars = Rating::new(3).expect("stars");
    assert_eq!(first, content.map(|content| (PathBuf::from("/lib"), content, stars)));
    drop(library.on(Msg::from(writeback::Msg::Switch(false))));
    assert_eq!(written(&rate(&mut library, 5)), Vec::<PathBuf>::new());
}

#[test]
fn turning_a_photo_still_writes_its_details_when_switched_on() {
    let mut library = library(&["a.jpg"]);
    library.write_back = Details::AlsoInPhotos;
    choose(&mut library, &["a.jpg"]);
    let turn = edit::Msg::Apply(Edit::Rotate(Rotation::quarter_turns(1)));
    let commands = library.on(turn.into());
    assert_eq!(written(&commands), [PathBuf::from("a.jpg")], "the writer leaves turns out");
}

#[test]
fn the_chosen_photos_are_written_into_on_request() {
    let mut library = library(&["a.jpg", "b.heic", "c.nef"]);
    choose(&mut library, &["a.jpg", "b.heic", "c.nef"]);
    let commands = library.on(writeback::Msg::Chosen.into());
    let mut names = written(&commands);
    names.sort();
    assert_eq!(names, [PathBuf::from("a.jpg"), PathBuf::from("b.heic")]);
    assert_eq!(library.notice, None);
    assert_eq!(library.write_back, Details::InSidecars, "once, without switching it on");
}

#[test]
fn asking_to_write_into_photos_that_cannot_hold_details_says_so() {
    let mut library = library(&["b.dng", "c.mov"]);
    choose(&mut library, &["b.dng", "c.mov"]);
    let commands = library.on(writeback::Msg::Chosen.into());
    assert_eq!(written(&commands), Vec::<PathBuf>::new());
    let said = library.notice.as_deref();
    assert_eq!(said, Some("Raw files and videos keep their details in sidecars only."));
}

#[test]
fn nothing_is_written_without_an_open_library() {
    let mut library = library(&["a.jpg"]);
    library.root = None;
    choose(&mut library, &["a.jpg"]);
    assert_eq!(library.write_into(&[at(&library, "a.jpg")]).len(), 0);
}
