use std::path::Path;

use sin_catalog::Albums;

use super::super::tests::stars;
use super::*;
use crate::app::library::testing::{choosing, found};
use crate::app::library::{folders, viewer};

fn root() -> PathBuf {
    "/lib".into()
}

/// What a sidecar gives a photo: a caption.
fn captioned(name: &str) -> (PathBuf, u16, Meta) {
    (name.into(), 0, Meta { caption: Some("At the lake".into()), ..Meta::default() })
}

fn says(library: &mut Library, told: Retold) -> Vec<Cmd> {
    let files = vec!["/lib/a.jpg.xmp".into()];
    library.folders(folders::Msg::Retold(root(), files, Box::new(told)))
}

fn photos(told: Vec<(PathBuf, u16, Meta)>) -> Retold {
    Retold { photos: told, ..Retold::default() }
}

fn caption(library: &Library, name: &str) -> Option<String> {
    let at = library.catalog.find(Path::new(name))?;
    library.catalog.get(at)?.meta.caption.clone()
}

#[test]
fn files_written_are_read_again() {
    let mut library = choosing(&["a.jpg"], &[]);
    let files = vec![PathBuf::from("/lib/a.jpg.xmp")];
    let asked = library.folders(folders::Msg::Written(files.clone()));
    assert_eq!(asked, [Cmd::Retell { root: root(), files }]);
    assert_eq!(library.folders(folders::Msg::Written(vec![])), []);
}

#[test]
fn what_another_program_said_shows_at_once_with_the_photo_still_open() {
    let mut library = choosing(&["a.jpg", "b.jpg"], &["b.jpg"]);
    stars(&mut library);
    library.tasks.finish(Kind::Save);
    drop(library.answer(viewer::Msg::Open(0).into()));
    drop(says(&mut library, photos(vec![captioned("a.jpg")])));
    assert_eq!(caption(&library, "a.jpg").as_deref(), Some("At the lake"));
    assert_eq!(library.viewer.as_ref().map(|viewer| viewer.at), Some(0));
    assert!(library.history.can_undo(), "the stars of the other can still go");
    let said = "Another program changed what is said of 1 photo.";
    assert_eq!(library.notice.as_deref(), Some(said));
}

#[test]
fn the_apps_own_writing_changes_nothing() {
    let mut library = choosing(&["a.jpg"], &["a.jpg"]);
    stars(&mut library);
    library.tasks.finish(Kind::Save);
    library.notice = None;
    let own = library.catalog.get(0).map(|entry| Meta::clone(&entry.meta)).expect("there");
    let albums = Some(library.catalog.albums.clone());
    let told = Retold { albums, ..photos(vec![("a.jpg".into(), 0, own)]) };
    assert_eq!(says(&mut library, told), []);
    assert!(library.history.can_undo() && library.notice.is_none());
}

#[test]
fn what_was_undone_elsewhere_can_not_be_undone_here() {
    let mut library = choosing(&["a.jpg"], &["a.jpg"]);
    stars(&mut library);
    library.tasks.finish(Kind::Save);
    drop(says(&mut library, photos(vec![captioned("a.jpg")])));
    assert!(!library.history.can_undo());
}

#[test]
fn albums_changed_on_another_computer_are_shown() {
    let mut library = choosing(&["a.jpg"], &[]);
    let mut albums = Albums::default();
    albums.add("Trip", [Path::new("a.jpg")]);
    drop(says(&mut library, Retold { albums: Some(albums), ..Retold::default() }));
    assert_eq!(library.overview.albums, [("Trip".to_owned(), 1)]);
    assert_eq!(library.notice, None);
}

#[test]
fn what_is_saved_meanwhile_has_them_read_again_after_it() {
    let mut library = choosing(&["a.jpg"], &["a.jpg"]);
    stars(&mut library);
    library.tasks.start(Kind::Save, 0);
    let again = says(&mut library, photos(vec![captioned("a.jpg")]));
    assert!(matches!(&again[..], [Cmd::Retell { files, .. }] if files.len() == 1));
    assert_eq!(caption(&library, "a.jpg"), None);
}

#[test]
fn a_reading_under_way_or_an_unknown_photo_has_the_library_read_again() {
    let mut library = choosing(&["a.jpg"], &[]);
    library.tasks.start(Kind::Open, 0);
    assert_eq!(says(&mut library, photos(vec![captioned("a.jpg")])), []);
    assert!(library.noticed && caption(&library, "a.jpg").is_none());
    library.tasks.finish(Kind::Open);
    let read = says(&mut library, photos(vec![captioned("new.jpg")]));
    assert!(matches!(&read[..], [Cmd::Open { again: false, .. }]), "{read:?}");
}

#[test]
fn what_was_read_for_another_library_is_nothing_to_this_one() {
    let mut library = choosing(&["a.jpg"], &[]);
    let told = Box::new(photos(vec![captioned("a.jpg")]));
    assert_eq!(library.folders(folders::Msg::Retold("/other".into(), vec![], told)), []);
    assert_eq!(caption(&library, "a.jpg"), None);
}

#[test]
fn a_reading_of_every_file_says_what_it_found() {
    let reuse = |altered: usize| {
        let altered = (0..altered).map(|n| PathBuf::from(format!("{n}.jpg"))).collect();
        Reuse { kept: 0, read: 1200, altered }
    };
    let told = |again: bool, (reuse, unkept): (Reuse, Option<&str>)| {
        let found = found(vec![], vec![]);
        let opened = Opened { reuse, unkept: unkept.map(str::to_owned), ..found.opened };
        super::told(&Found { opened, again, ..Found::default() })
    };
    let fine = "Read 1,200 files again. All hold what they held before.";
    assert_eq!(told(true, (reuse(0), None)).as_deref(), Some(fine));
    let changed = "Read 1,200 files again. 3 hold something else than before: 0.jpg, 1.jpg, 2.jpg.";
    assert_eq!(told(true, (reuse(3), None)).as_deref(), Some(changed));
    assert!(told(true, (reuse(4), None)).is_some_and(|said| said.ends_with("2.jpg, and more.")));
    assert_eq!(told(false, (reuse(3), None)), None);
    let why = "What was read could not be kept, so it has to be read again next time: full.";
    assert_eq!(told(false, (reuse(0), Some("full"))).as_deref(), Some(why));
}
