//! Collages: the dialog from the Tools menu, and what it sends.

use eframe::egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use sin_library::collage::{CollageOptions, Shape, Style};

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::Cmd as LibraryCmd;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn opened() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let mut harness = harness(app);
    press(&mut harness, "Tools");
    press(&mut harness, "Make a collage\u{2026}");
    harness
}

fn sent(harness: &Harness<'static, State>) -> Option<(usize, CollageOptions)> {
    harness.state().sent.iter().find_map(|command| match command {
        Cmd::Library(LibraryCmd::Collage(making)) => Some((making.items.len(), making.options)),
        _ => None,
    })
}

#[test]
fn the_dialog_sets_style_shape_and_background_then_makes_the_collage() {
    let mut harness = opened();
    harness.get_by_label("Collage of 2 photos");
    press(&mut harness, "Grid");
    press(&mut harness, "Space between photos");
    press(&mut harness, "Square");
    press(&mut harness, "Black");
    press(&mut harness, "Make collage");
    let options =
        CollageOptions { style: Style::Grid, shape: Shape::ALL[3], white: false, spaced: false };
    assert_eq!(sent(&harness), Some((2, options)));
    assert!(!harness.state().app.library.collaging.open);
}

#[test]
fn piles_have_no_spacing_and_the_dialog_can_be_left() {
    let mut harness = opened();
    press(&mut harness, "Pile");
    let spacing = harness.get_by_role_and_label(Role::CheckBox, "Space between photos");
    assert!(spacing.accesskit_node().is_disabled());
    press(&mut harness, "White");
    press(&mut harness, "Cancel");
    assert!(!harness.state().app.library.collaging.open);
    assert_eq!(sent(&harness), None);
}

#[test]
fn enter_makes_the_collage() {
    let mut harness = opened();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(sent(&harness).map(|(count, _)| count), Some(2));
}
