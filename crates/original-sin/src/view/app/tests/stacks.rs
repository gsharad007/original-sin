//! A RAW+JPEG pair that is also a Live Photo, shown and handled as one.

use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog};

use super::{App, harness};
use crate::app::library::testing::entry;
use crate::app::library::{self as lib, viewer};

fn stacked_app() -> App {
    let names = ["trip/img_1.jpg", "trip/img_1.cr3", "trip/img_1.mov", "b.jpg"];
    let entries = names.iter().map(|name| entry(name, "2024:03:01 10:00:00")).collect();
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(entries, Albums::default()), None);
    app
}

fn find(app: &App, name: &str) -> usize {
    let entries = app.library.catalog.entries();
    entries.iter().position(|entry| entry.name() == name).expect(name)
}

#[test]
fn the_stack_pairs_switch_shows_a_stacks_files_apart_and_back() {
    let mut harness = harness(stacked_app());
    harness.run();
    assert_eq!(harness.state().app.library.shown.len(), 2);
    harness.get_by_label("Stack pairs").click();
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.separate_pairs && library.shown.len() == 4);
    harness.get_by_label("Stack pairs").click();
    harness.run();
    assert!(!harness.state().app.library.separate_pairs);
}

#[test]
fn highlights_are_turned_on_and_off_above_the_grid() {
    let mut harness = harness(stacked_app());
    harness.get_by_label("\u{2728} Highlights").click();
    harness.run();
    assert!(harness.state().app.library.highlights.is_some());
    harness.get_by_label("2 highlights of 2 photos");
    harness.get_by_label("\u{2728} Highlights").click();
    harness.run();
    assert!(harness.state().app.library.highlights.is_none());
}

#[test]
fn the_details_name_the_files_kept_with_a_photo() {
    let mut app = stacked_app();
    app.library.focus = Some(find(&app, "img_1.jpg"));
    let harness = harness(app);
    harness.get_by_label("Stacked with img_1.cr3, img_1.mov");
}

#[test]
fn the_viewer_switches_to_the_raw_and_plays_the_live_photo() {
    let mut app = stacked_app();
    let (cover, raw, live) =
        (find(&app, "img_1.jpg"), find(&app, "img_1.cr3"), find(&app, "img_1.mov"));
    drop(app.step(viewer::Msg::Open(cover).into()));
    let mut harness = harness(app);
    harness.run();
    harness.get_by_label("JPEG");
    harness.get_by_label("CR3").click();
    harness.run();
    assert_eq!(harness.state().app.library.current(), Some(raw));
    harness.get_by_label("Live").click();
    harness.run();
    assert_eq!(harness.state().app.library.current(), Some(live));
    let played = harness.state().sent.iter().any(|command| {
        matches!(command, crate::app::Cmd::Library(lib::Cmd::Play { path, .. }) if path.ends_with("img_1.mov"))
    });
    assert!(played, "sent {:?}", harness.state().sent);
}
