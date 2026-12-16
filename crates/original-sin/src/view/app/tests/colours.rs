//! The screen's colours, chosen under Tools.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, harness, library_app};
use crate::app::library::colours::Colours;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

#[test]
fn the_screens_colours_are_chosen_under_tools() {
    let mut harness = harness(library_app());
    press(&mut harness, "Tools");
    press(&mut harness, "Screen colours");
    press(&mut harness, "Wide (Display P3)");
    assert_eq!(harness.state().app.library.screen, Colours::Wide);
    if harness.query_by_label("The screen's own profile\u{2026}").is_none() {
        press(&mut harness, "Tools");
        press(&mut harness, "Screen colours");
    }
    press(&mut harness, "The screen's own profile\u{2026}");
    let sent = &harness.state().sent;
    let asked = |c: &crate::app::Cmd| {
        matches!(c, crate::app::Cmd::Library(crate::app::library::Cmd::PickProfile))
    };
    assert!(sent.iter().any(asked), "{sent:?}");
}

#[test]
fn the_chosen_profile_is_named() {
    let mut app = library_app();
    app.library.screen = Colours::Profile("/colour/my screen.icc".into());
    let mut harness = harness(app);
    press(&mut harness, "Tools");
    press(&mut harness, "Screen colours");
    harness.get_by_label("Profile: my screen.icc");
    press(&mut harness, "Standard (sRGB)");
    assert_eq!(harness.state().app.library.screen, Colours::Standard);
}
