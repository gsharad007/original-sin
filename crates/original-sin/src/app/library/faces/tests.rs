use sin_catalog::Catalog;
use sin_faces::Signature;
use sin_sight::faces::Searched;

use super::*;
use crate::app::library::testing::entry;

const AREA: Area = Area { x: 5000, y: 4000, w: 2000, h: 2000 };

fn signature(seed: f32) -> Signature {
    Signature::made_up(seed).expect("signature")
}

/// Two photos with one face each, searched, in an open library.
fn library() -> Library {
    library_of(["a.jpg", "b.jpg"])
}

/// Photos or videos with one face each, searched, in an open library.
fn library_of(names: [&str; 2]) -> Library {
    let mut library = Library { root: Some("/lib".into()), ..Library::default() };
    let entries =
        vec![entry(names[0], "2024:01:01 10:00:00"), entry(names[1], "2024:01:02 10:00:00")];
    let spotted = Spotted { area: AREA, signature: Some(signature(1.0)), apart: false };
    let searched = Searched { recognised: true, faces: vec![spotted] };
    let found: Vec<_> = entries.iter().map(|e| (e.facts.content, searched.clone())).collect();
    library.adopt(Catalog::new(entries, sin_catalog::Albums::default()), None);
    library.faces.index.extend(found);
    library
}

fn group() -> Group {
    Group { faces: vec![("a.jpg".into(), AREA), ("b.jpg".into(), AREA)], guess: None }
}

#[test]
fn finding_sends_every_photo_with_what_is_known() {
    let mut library = library();
    let commands = library.faces(Msg::Find);
    let [Cmd::FindFaces(Hunt { photos, known, .. })] = &commands[..] else {
        panic!("{commands:?}")
    };
    assert_eq!(photos.len(), 2);
    assert_eq!(known.len(), 2);
    assert!(library.tasks.is_running(Kind::Faces));
    assert!(library.faces(Msg::Find).is_empty(), "not while a search runs");
}

#[test]
fn videos_are_searched_and_counted_apart_from_photos() {
    let mut library = library_of(["a.jpg", "clip.mp4"]);
    let index = std::mem::take(&mut library.faces.index);
    let commands = library.faces(Msg::Find);
    let [Cmd::FindFaces(Hunt { photos, .. })] = &commands[..] else { panic!("{commands:?}") };
    assert!(photos.iter().any(|(path, _)| path.ends_with("clip.mp4")), "{photos:?}");
    drop(library.faces(Msg::Found(Ok(Search { index, note: None }))));
    assert_eq!(library.notice.as_deref(), Some("Faces found in 1 photo and 1 video."));
}

#[test]
fn found_faces_are_kept_counted_and_grouped() {
    let mut library = library();
    let index = std::mem::take(&mut library.faces.index);
    let search = || Search { index: index.clone(), note: Some("No model.".into()) };
    assert!(library.faces(Msg::Found(Ok(search()))).is_empty(), "no search was under way");
    assert_eq!(library.overview.things, [], "no faces, no people");
    library.tasks.start(Kind::Faces, 0);
    let commands = library.faces(Msg::Found(Ok(search())));
    let [Cmd::GroupFaces(gathering)] = &commands[..] else { panic!("{commands:?}") };
    let candidates = gathering.candidates();
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().all(|c| c.name.is_none()));
    assert_eq!(library.notice.as_deref(), Some("Faces found in 2 photos. No model."));
    assert_eq!(library.overview.things, [("people".to_owned(), 2)], "found faces are people");
    library.tasks.start(Kind::Faces, 0);
    assert_eq!(library.faces(Msg::Found(Err("Stopped.".into()))), Vec::<Cmd>::new());
    assert_eq!(library.notice.as_deref(), Some("Stopped."));
}

/// Gathers the two faces into a group and puts it on show.
fn show_group(library: &mut Library) {
    drop(library.faces(Msg::Grouped(library.faces.asked, vec![group()])));
    drop(library.faces(Msg::Choose(0)));
}

fn grouped() -> Library {
    let mut library = library();
    show_group(&mut library);
    library
}

/// Whether these gather faces again that are all like this.
fn regroup(commands: &[Cmd], is_so: impl Fn(&Candidate) -> bool) -> bool {
    let are_so = |gathering: &Gathering| gathering.candidates().iter().all(&is_so);
    commands.iter().any(|c| matches!(c, Cmd::GroupFaces(gathering) if are_so(gathering)))
}

#[test]
fn naming_a_group_names_each_face_and_undoes_in_one_step() {
    let mut library = grouped();
    assert_eq!(library.shown.len(), 2);
    assert_eq!(library.faces.chosen, Some(0));
    let commands = library.faces(Msg::Name(" Ada ".into()));
    assert!(commands.iter().any(|c| matches!(c, Cmd::Write { items, .. } if items.len() == 2)));
    assert!(regroup(&commands, |face| face.name.as_deref() == Some("Ada")));
    assert_eq!(library.collection, Collection::Person("Ada".into()));
    let named = library.catalog.entries().iter().filter(|e| e.meta.has_person("Ada")).count();
    assert_eq!(named, 2);
    drop(library.edit(super::super::edit::Msg::Undo));
    assert!(library.catalog.entries().iter().all(|e| e.meta.people.is_empty()));
}

#[test]
fn boxes_picks_and_bad_choices_change_nothing_else() {
    let mut library = library();
    drop(library.faces(Msg::Boxes(true)));
    drop(library.faces(Msg::Pick(Some(AREA))));
    assert!(library.faces.boxes && library.faces.picked == Some(AREA));
    drop(library.faces(Msg::Choose(3)));
    assert_eq!(library.faces.chosen, None);
    assert!(library.faces(Msg::Name("Ada".into())).is_empty(), "no group on show");
    show_group(&mut library);
    assert_eq!(library.faces(Msg::Name("  ".into())), Vec::<Cmd>::new());
    library.faces.index = Index::default();
    assert!(library.regroup().is_empty() && library.faces.groups.is_empty());
}

#[test]
fn the_typed_name_is_kept_until_used_and_other_views_end_the_choice() {
    let mut library = grouped();
    drop(library.faces(Msg::Draft("Ad".into())));
    assert_eq!(library.faces.draft, "Ad");
    drop(library.faces(Msg::Name("Ada".into())));
    assert_eq!(library.faces.draft, "");
    drop(library.faces(Msg::Choose(0)));
    library.browse(super::super::browse::Msg::Show(Collection::All));
    assert_eq!(library.faces.chosen, None);
}

#[test]
fn photos_outline_found_and_named_faces_once_each() {
    let mut library = library();
    assert_eq!(library.faces_on(0), [(AREA, None)]);
    let elsewhere = Area { x: 2000, y: 2000, w: 1000, h: 1000 };
    let near = Area { x: 5100, ..AREA };
    let named = [("Ada", near), ("Bo", elsewhere)];
    let people = named.map(|(name, area)| Face { name: name.into(), area: Some(area) });
    let unplaced = Face { name: "Cy".into(), area: None };
    for face in people.into_iter().chain([unplaced]) {
        drop(library.catalog.apply(&[0], &Edit::AddPerson(face)));
    }
    assert_eq!(library.faces_on(0), [(AREA, Some("Ada")), (elsewhere, Some("Bo"))]);
    assert_eq!(library.faces_on(9), Vec::<(Area, Option<&str>)>::new());
}

/// The library with its one group on show and `b.jpg` chosen.
fn showing_the_group() -> Library {
    let mut library = grouped();
    let b = library.catalog.find(std::path::Path::new("b.jpg")).expect("b");
    library.selected = [b].into();
    library
}

fn apart(library: &Library, name: &str) -> bool {
    library.gathering().candidates().iter().any(|c| c.apart && c.photo.ends_with(name))
}

#[test]
fn a_wrong_face_leaves_the_group_for_good_until_undone() {
    let mut library = showing_the_group();
    let commands = library.faces(Msg::NotThem);
    assert!(matches!(&commands[..], [Cmd::SaveFaces(_)]), "{commands:?}");
    assert_eq!((library.faces.groups[0].faces.len(), library.shown.len()), (1, 1));
    assert!(apart(&library, "b.jpg") && !apart(&library, "a.jpg"));
    let commands = library.undo();
    assert!(regroup(&commands, |face| !face.apart));
    assert!(commands.iter().any(|c| matches!(c, Cmd::SaveFaces(_))));
}

#[test]
fn taking_every_face_out_closes_the_group() {
    let mut library = library();
    assert!(library.faces(Msg::NotThem).is_empty(), "no group on show");
    let mut library = showing_the_group();
    library.selected = library.shown.iter().copied().collect();
    drop(library.faces(Msg::NotThem));
    assert!(library.faces.groups.is_empty() && library.faces.chosen.is_none());
    assert_eq!(library.collection, Collection::All);
}

#[test]
fn faces_taken_out_during_a_search_stay_out() {
    let mut library = showing_the_group();
    let index = library.faces.index.clone();
    drop(library.faces(Msg::NotThem));
    library.tasks.start(Kind::Faces, 0);
    let commands = library.faces(Msg::Found(Ok(Search { index, note: None })));
    assert!(commands.iter().any(|c| matches!(c, Cmd::SaveFaces(_))), "{commands:?}");
    assert!(apart(&library, "b.jpg"));
}
