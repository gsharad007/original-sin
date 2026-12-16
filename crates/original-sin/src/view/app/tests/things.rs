//! What photos show: named from the Tools menu, browsed under Things.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::Collection;
use sin_things::Seen;

use super::{State, harness, library_app};
use crate::app::library as lib;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

/// The library with its first photo named as showing a dog.
fn with_a_dog() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let a = app.library.catalog.find(std::path::Path::new("a.jpg")).expect("a");
    let first = app.library.catalog.entries()[a].facts.content;
    let dog = vec![Seen { word: "dog".into(), sure: 90 }, Seen { word: "beagle".into(), sure: 70 }];
    app.library.things.extend([(first, dog)]);
    app.library.see_things();
    harness(app)
}

#[test]
fn naming_starts_from_the_tools_menu() {
    let mut harness = with_a_dog();
    press(&mut harness, "Tools");
    press(&mut harness, "Find what photos show");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::FindThings(_)))));
}

#[test]
fn things_are_listed_and_shown_with_the_photo() {
    let mut harness = with_a_dog();
    press(&mut harness, "Things (2)");
    press(&mut harness, "beagle   1");
    assert_eq!(harness.state().app.library.collection, Collection::Thing("beagle".into()));
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    harness.get_by_label("Shows");
    harness.get_by_label("dog  \u{2716}");
}

#[test]
fn a_wrong_word_is_taken_off_from_the_details() {
    let mut harness = with_a_dog();
    harness.state_mut().app.library.focus =
        harness.state().app.library.catalog.find(std::path::Path::new("a.jpg"));
    harness.run();
    press(&mut harness, "beagle  \u{2716}");
    let a = &harness.state().app.library.catalog;
    let a = a.find(std::path::Path::new("a.jpg")).and_then(|at| a.get(at)).expect("a");
    assert_eq!(a.things, ["dog"]);
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::SaveThings(_)))));
}
