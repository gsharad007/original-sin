//! Naming the people on a photo.

use super::*;

#[test]
fn people_are_added_once_and_removed_by_name() {
    let face = Face { name: " Ada ".into(), area: None };
    let meta = Edit::AddPerson(face.clone()).applied(&Meta::default());
    let meta = Edit::AddPerson(face).applied(&meta);
    assert_eq!(meta.names().into_iter().collect::<Vec<_>>(), ["Ada"]);
    assert!(meta.has_person("ada"));
    assert_eq!(Edit::RemovePerson("ADA".into()).applied(&meta).people, Vec::<Face>::new());
    let blank = Edit::AddPerson(Face { name: " ".into(), area: None });
    assert!(blank.applied(&Meta::default()).is_empty());
}

#[test]
fn a_person_is_added_again_only_where_another_face_of_theirs_is() {
    let ada = |x: Option<u16>| {
        Edit::AddPerson(Face { name: "Ada".into(), area: x.map(|x| Area { x, y: 1, w: 2, h: 2 }) })
    };
    let people = |edits: &[Edit]| {
        edits.iter().fold(Meta::default(), |meta, edit| edit.applied(&meta)).people.len()
    };
    assert_eq!(people(&[ada(Some(1)), ada(None)]), 1, "on the photo already");
    assert_eq!(people(&[ada(Some(1)), ada(Some(1))]), 1, "the same face");
    assert_eq!(people(&[ada(Some(1)), ada(Some(9))]), 2, "another face, as in a mirror");
    let ben = Edit::AddPerson(Face { name: "Ben".into(), area: None });
    assert_eq!(people(&[ada(Some(1)), ben]), 2);
}
