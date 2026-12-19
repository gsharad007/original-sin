//! Text in photos: read from the Tools menu, searched with text:word.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, first_content, harness, idle_app, press};
use crate::app::library as lib;

/// The library with "bakery 1987" read in its first photo.
fn with_a_sign() -> Harness<'static, State> {
    let mut app = idle_app();
    let first = first_content(&app);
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
