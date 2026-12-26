use super::*;

#[test]
fn an_answer_to_an_older_asking_brings_no_group_back() {
    let mut library = grouped();
    let older = library.faces.asked;
    drop(library.faces(Msg::Name("Ada".into())));
    assert_eq!(library.faces.groups, [], "gone at once");
    drop(library.faces(Msg::Grouped(older, vec![group()])));
    assert_eq!(library.faces.groups, []);
    drop(library.load(super::super::load::Msg::Open("/other".into())));
    assert!(library.faces.asked > older + 1, "nor one asked for by the library left");
}

#[test]
fn the_group_on_show_stays_on_show_while_it_is_the_same_faces() {
    let mut library = grouped();
    let asked = library.faces.asked;
    let mut larger = group();
    larger.faces.push(("c.jpg".into(), AREA));
    drop(library.faces(Msg::Grouped(asked, vec![larger.clone(), group()])));
    assert_eq!(library.faces.chosen, Some(1));
    drop(library.faces(Msg::Grouped(asked, vec![larger])));
    assert_eq!(library.faces.chosen, None, "faces not on show would be named too");
}
