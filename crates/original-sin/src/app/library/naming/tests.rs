use std::collections::BTreeSet;
use std::path::Path;

use sin_catalog::shares::Share;
use sin_catalog::{Edit, Face};

use super::*;
use crate::app::library::{browse, edit, testing};

fn tag(name: &str) -> Tag {
    Tag::parse(name).expect("tag")
}

/// Two photos, both in an album within another and both chosen.
fn library() -> Library {
    let mut library = testing::choosing(&["a.jpg", "b.jpg"], &["a.jpg", "b.jpg"]);
    let photos = ["a.jpg", "b.jpg"].map(Path::new);
    library.catalog.albums.add("Holidays/Rome", photos);
    library.recount();
    library
}

/// Asks for another name for `what`, types it and confirms.
fn name(library: &mut Library, what: What, typed: &str) -> Vec<Cmd> {
    drop(library.naming(Msg::Ask(what)));
    drop(library.naming(Msg::Type(typed.into())));
    library.naming(Msg::Confirm)
}

fn albums(library: &Library) -> Vec<&str> {
    library.catalog.albums.names().collect()
}

#[test]
fn an_album_is_renamed_with_those_within_it_shared_as_before_and_shown() {
    let mut library = library();
    let share = Share::new(BTreeSet::from(["ann@example.com".to_owned()]), false);
    library.shares.set("Holidays/Rome", share.clone());
    library.browse(browse::Msg::Show(Collection::Album("Holidays/Rome".into())));
    let commands = name(&mut library, What::Album("Holidays".into()), "Away");
    assert!(commands.iter().any(|command| matches!(command, Cmd::SaveShares { .. })));
    assert_eq!(albums(&library), ["Away/Rome"]);
    assert_eq!(library.shares.get("Away/Rome"), Some(&share));
    assert_eq!(library.shares.get("Holidays/Rome"), None);
    assert_eq!(library.collection, Collection::Album("Away/Rome".into()));
    assert_eq!((library.shown.len(), &library.naming), (2, &None));
    drop(library.undo());
    assert_eq!(albums(&library), ["Holidays/Rome"]);
    assert_eq!(library.shares.get("Holidays/Rome"), Some(&share));
    assert_eq!(library.shares.get("Away/Rome"), None);
}

/// An album put within itself takes the name one within it had.
#[test]
fn sharing_follows_albums_that_pass_their_names_on() {
    let mut library = library();
    let share = |name: &str| Share::new(BTreeSet::from([name.to_owned()]), true);
    library.catalog.albums.add("A", [Path::new("a.jpg")]);
    library.catalog.albums.add("A/B", [Path::new("a.jpg")]);
    library.shares.set("A", share("outer"));
    library.shares.set("A/B", share("inner"));
    drop(name(&mut library, What::Album("A".into()), "A/B"));
    assert_eq!(library.shares.get("A/B"), Some(&share("outer")));
    assert_eq!(library.shares.get("A/B/B"), Some(&share("inner")));
    drop(library.undo());
    assert_eq!(library.shares.get("A"), Some(&share("outer")));
    assert_eq!(library.shares.get("A/B"), Some(&share("inner")));
    assert_eq!(library.shares.get("A/B/B"), None);
}

#[test]
fn a_name_that_will_not_do_says_why_and_keeps_the_dialog() {
    let mut library = library();
    library.catalog.albums.add("Oslo", [Path::new("a.jpg")]);
    for (typed, why) in [(" / ", "Type a name."), ("Oslo", "There is already an album")] {
        let commands = name(&mut library, What::Album("Holidays/Rome".into()), typed);
        assert_eq!(commands, Vec::<Cmd>::new());
        let naming = library.naming.clone().expect("still open");
        assert!(naming.problem(&library).expect("a problem").starts_with(why), "{typed}");
    }
    drop(library.naming(Msg::Cancel));
    assert_eq!(library.naming, None);
    assert!(
        library.naming(Msg::Confirm).is_empty() && library.naming(Msg::Type("x".into())).is_empty()
    );
}

#[test]
fn a_keyword_is_renamed_on_every_photo_with_its_other_words_in_one_step() {
    let mut library = library();
    drop(library.edit(edit::Msg::Apply(Edit::AddTag(tag("Places/Sea")))));
    drop(name(&mut library, What::Words(tag("Places")), "spots, haunts"));
    drop(library.naming(Msg::Ask(What::Words(tag("Places")))));
    assert_eq!(library.naming.as_ref().map(|n| n.typed.as_str()), Some("haunts, spots"));
    library.browse(browse::Msg::Show(Collection::Tag(tag("Places"))));
    let commands = name(&mut library, What::Keyword(tag("Places")), "Where");
    assert!(
        matches!(&commands[..], [Cmd::Write { items, .. }, Cmd::SaveAlbums { .. }] if items.len() == 2)
    );
    assert_eq!(library.collection, Collection::Tag(tag("Where")));
    assert_eq!(library.shown.len(), 2);
    library.browse(browse::Msg::Show(Collection::Tag(tag("Where/Sea"))));
    let within = library.shown.len();
    drop(name(&mut library, What::Keyword(tag("Where")), "Spots"));
    assert_eq!(library.collection, Collection::Tag(tag("Spots/Sea")), "one within it follows");
    assert_eq!(library.shown.len(), within);
    drop(library.undo());
    library.browse(browse::Msg::Show(Collection::All));
    library.browse(browse::Msg::Search("#haunts".into()));
    assert_eq!(library.shown.len(), 2, "by another word");
    drop(library.undo());
    let tags = |library: &Library| {
        library.overview.tags.iter().map(|(t, _)| t.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(tags(&library), ["Places", "Places/Sea"]);
    assert_eq!(library.catalog.albums.synonyms_of(&tag("Places")).count(), 2);
}

#[test]
fn renaming_someone_to_another_name_there_makes_them_one_person() {
    let mut library = library();
    for name in ["Ada", "Ada King"] {
        let face = Face { name: name.into(), area: None };
        drop(library.edit(edit::Msg::Apply(Edit::AddPerson(face))));
    }
    library.browse(browse::Msg::Show(Collection::Person("Ada".into())));
    drop(name(&mut library, What::Person("Ada".into()), "Ada King"));
    assert_eq!(library.overview.people, [("Ada King".to_owned(), 2)]);
    assert_eq!(library.catalog.get(0).expect("photo").meta.people.len(), 1, "named once");
    assert_eq!(library.shown.len(), 2);
    drop(library.undo());
    assert_eq!(library.overview.people.len(), 2);
}
