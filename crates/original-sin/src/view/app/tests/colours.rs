//! The screen's colours, and speed or quality, chosen under Tools.

use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::Queryable;

use super::{harness, library_app, press, press_tool, tool_opened};
use crate::app::library::colours::Colours;

#[test]
fn the_screens_colours_are_chosen_under_tools() {
    let mut harness = harness(library_app());
    press_tool(&mut harness, "Screen colours");
    press(&mut harness, "Wide (Display P3)");
    assert_eq!(harness.state().app.library.screen, Colours::Wide);
    if harness.query_by_label("The screen's own profile\u{2026}").is_none() {
        press_tool(&mut harness, "Screen colours");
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
    let mut harness = tool_opened(app, "Screen colours");
    harness.get_by_label("Profile: my screen.icc");
    press(&mut harness, "Standard (sRGB)");
    assert_eq!(harness.state().app.library.screen, Colours::Standard);
}

#[test]
fn speed_or_quality_is_chosen_under_tools() {
    let mut harness = tool_opened(library_app(), "Speed or quality");
    let before = harness.state().app.library.pace;
    for label in ["Photo while a slider moves", "Making PNG and AVIF copies"] {
        harness.get_by_role_and_label(Role::Slider, label).focus();
        harness.run();
        harness.key_press(egui::Key::ArrowRight);
        harness.run();
    }
    let after = harness.state().app.library.pace;
    assert_eq!((after.editing, after.copies), (before.editing + 1, before.copies + 1));
}
