//! Culling help: judged from the Tools menu, reviewed in the sidebar.

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Flag, Quality};

use super::{App, app_of, harness, idle_app, library_app, press, tool_opened};
use crate::app::library::{self as lib, testing::entry};

/// Each photo's content, with what judging found of it.
fn judge(app: &mut App, found: &[(&str, Quality)]) {
    let library = &mut app.library;
    let mut qualities = library.qualities.clone();
    for (name, quality) in found {
        let at = library.catalog.find(std::path::Path::new(name)).expect("there");
        qualities.extend([(library.catalog.entries()[at].facts.content, *quality)]);
    }
    library.tasks.start(crate::app::tasks::Kind::Judging, 0);
    drop(library.on(lib::judging::Msg::Done(Ok(qualities)).into()));
}

#[test]
fn judging_starts_from_the_tools_menu() {
    let app = idle_app();
    let harness = tool_opened(app, "Find blurry photos, shut eyes and bursts");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::Judge(_)))));
}

#[test]
fn blurry_photos_and_shut_eyes_are_listed_and_told() {
    let mut app = library_app();
    let blink = Quality { sharpness: 5, faces: 2, eyes_closed: 2 };
    judge(&mut app, &[("a.jpg", blink), ("b.jpg", Quality { sharpness: 90, ..blink })]);
    let mut harness = harness(app);
    press(&mut harness, "Blurry   1");
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    harness.get_by_label("Looks blurry \u{b7} 2 people's eyes look shut");
    press(&mut harness, "Eyes shut   2");
    assert_eq!(harness.state().app.library.shown.len(), 2);
}

/// A library holding one burst of three shots, the middle one sharpest.
fn a_burst() -> App {
    let shot = |name: &str, second: u8| {
        let mut entry = entry(name, &format!("2024:03:01 10:00:{second:02}"));
        entry.facts.camera = sin_core::Camera::parse("pixel");
        entry
    };
    let entries = vec![shot("a.jpg", 0), shot("b.jpg", 1), shot("c.jpg", 2)];
    let mut app = app_of(entries);
    let quality = |sharpness| Quality { sharpness, faces: 0, eyes_closed: 0 };
    judge(&mut app, &[("a.jpg", quality(30)), ("b.jpg", quality(90)), ("c.jpg", quality(30))]);
    app
}

#[test]
fn the_best_of_a_burst_is_marked_and_the_rest_let_go() {
    let mut harness = harness(a_burst());
    press(&mut harness, "Bursts   3");
    assert_eq!(harness.state().app.library.best_shots.len(), 1);
    press(&mut harness, "Keep the best of each burst");
    let flags: Vec<Flag> =
        harness.state().app.library.catalog.entries().iter().map(|e| e.meta.flag).collect();
    assert_eq!(flags, [Flag::Rejected, Flag::Unflagged, Flag::Rejected]);
}

#[test]
fn the_bursts_row_keeps_the_best_from_its_menu() {
    let mut harness = harness(a_burst());
    harness.get_by_label("Bursts   3").click_secondary();
    harness.run();
    press(&mut harness, "Keep the best of each burst");
    let rejected = harness.state().app.library.overview.rejected;
    assert_eq!(rejected, 2);
}

#[test]
fn the_row_over_copies_picks_how_alike_and_asks_about_the_spare_ones() {
    let twin = |name: &str| {
        let mut entry = entry(name, "2024:03:01 10:00:00");
        entry.facts.content = sin_core::ContentHash::from_bytes([1; 32]);
        entry
    };
    let mut harness = harness(app_of(vec![twin("a.jpg"), twin("b.jpg")]));
    press(&mut harness, "Copies and look-alikes");
    press(&mut harness, "How alike");
    press(&mut harness, "Somewhat alike");
    let likeness = harness.state().app.library.alikes.likeness;
    assert_eq!(likeness, sin_catalog::Likeness::Loose);
    harness.key_press(Key::Escape);
    harness.run();
    press(&mut harness, "Reject the spare copies\u{2026}");
    assert_eq!(harness.state().app.library.overview.rejected, 0);
    press(&mut harness, "Reject them");
    assert_eq!(harness.state().app.library.overview.rejected, 1);
}
