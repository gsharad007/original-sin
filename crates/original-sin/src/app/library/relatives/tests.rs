use super::*;
use crate::app::library::edit;
use crate::app::library::naming::{self, What};
use crate::app::library::testing::library;

fn ask(library: &mut Library, name: &str, change: impl FnOnce(&mut Relatives)) -> Vec<Cmd> {
    drop(library.relate(Msg::Ask(name.into())));
    let mut typed = library.relating.as_ref().expect("open").typed.clone();
    change(&mut typed);
    drop(library.relate(Msg::Type(typed)));
    library.relate(Msg::Confirm)
}

#[test]
fn what_is_typed_is_kept_with_the_library_and_can_be_undone() {
    let mut library = library(&["a.jpg"]);
    let sent = ask(&mut library, "Ada", |ada| ada.children = "Bo, Cy".into());
    assert!(matches!(&sent[..], [Cmd::SaveAlbums { .. }, ..]), "{sent:?}");
    assert!(library.relating.is_none());
    assert_eq!(library.catalog.albums.relatives("Bo").parents, "Ada");
    drop(library.edit(edit::Msg::Undo));
    assert_eq!(library.catalog.albums.relatives("Bo").parents, "");
}

#[test]
fn a_date_that_is_not_one_keeps_the_dialog_and_strangers_are_named() {
    let mut library = library(&["a.jpg"]);
    library.overview.people = vec![("Bo".into(), 3)];
    let typed = |ada: &mut Relatives| {
        ada.born = "in the war".into();
        ada.children = "Bo, Cy".into();
    };
    assert_eq!(ask(&mut library, "Ada", typed), Vec::<Cmd>::new());
    let relating = library.relating.clone().expect("still open");
    assert!(relating.problem().is_some_and(|why| why.contains("in the war")));
    assert_eq!(relating.unseen(&library), ["Cy"]);
    drop(library.relate(Msg::Cancel));
    assert!(library.relating.is_none() && library.relate(Msg::Confirm).is_empty());
    assert_eq!(library.catalog.albums.relatives("Bo"), Relatives::default());
}

#[test]
fn a_person_renamed_keeps_their_family() {
    let mut library = library(&["a.jpg"]);
    drop(ask(&mut library, "Ada", |ada| ada.children = "Bo".into()));
    drop(library.naming(naming::Msg::Ask(What::Person("Bo".into()))));
    drop(library.naming(naming::Msg::Type("Bob".into())));
    drop(library.naming(naming::Msg::Confirm));
    assert_eq!(library.catalog.albums.relatives("Ada").children, "Bob");
}
