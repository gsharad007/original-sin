//! Text in photos: read from the Tools menu, searched with text:word.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, harness, library_app};
use crate::app::library as lib;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

/// The library with "bakery 1987" read in its first photo.
fn with_a_sign() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let a = app.library.catalog.find(std::path::Path::new("a.jpg")).expect("a");
    let first = app.library.catalog.entries()[a].facts.content;
    app.library.writing.extend([(first, vec!["bakery".into(), "1987".into()])]);
    app.library.read_photos();
    harness(app)
}

#[test]
fn reading_starts_from_the_tools_menu() {
    let mut harness = with_a_sign();
    press(&mut harness, "Tools");
    press(&mut harness, "Read text in photos");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::ReadWriting(_)))));
}

#[test]
fn the_words_are_shown_with_the_photo() {
    let mut harness = with_a_sign();
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    harness.get_by_label("Reads bakery 1987");
}
