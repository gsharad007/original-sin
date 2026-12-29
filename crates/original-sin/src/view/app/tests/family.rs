//! Sharing albums with family: the album's menu, the dialog, and updating
//! from the Tools menu.

use std::collections::BTreeSet;

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::shares::Share;

use super::{State, asked_for, harness, library_app, press, press_tool};
use crate::app::Cmd;
use crate::app::library::Cmd as LibraryCmd;

fn sent_shares(harness: &Harness<'static, State>) -> Option<BTreeSet<String>> {
    harness.state().sent.iter().find_map(|command| match command {
        Cmd::Library(LibraryCmd::SaveShares { shares, .. }) => {
            shares.get("Trip").map(|share| share.people.clone())
        }
        _ => None,
    })
}

/// Presses the keys that pick, reject, rate and bin the chosen photos.
fn shortcuts(harness: &Harness<'static, State>) {
    for key in [Key::P, Key::X, Key::Num5, Key::Delete] {
        harness.key_press(key);
    }
}

/// What is said about each photo.
fn metas(harness: &Harness<'static, State>) -> Vec<sin_catalog::Meta> {
    let entries = harness.state().app.library.catalog.entries().iter();
    entries.map(|entry| entry.meta.clone()).collect()
}

/// Writes in the addresses field.
fn write(harness: &mut Harness<'static, State>, text: &str) {
    let addresses = "Their email addresses, separated by commas";
    harness.get_by_role_and_label(Role::MultilineTextInput, addresses).click();
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, addresses).type_text(text);
    harness.run();
}

#[test]
fn an_album_is_shared_from_its_menu_with_the_addresses_written() {
    let mut app = library_app();
    app.drive.client.id = "client".into();
    let mut harness = harness(app);
    press(&mut harness, "Albums");
    harness.get_by_label("Trip   1").click_secondary();
    harness.run();
    press(&mut harness, "Share with family\u{2026}");
    harness.get_by_label("Share \u{201c}Trip\u{201d} with family");
    harness.get_by_label("They may add photos of their own").click();
    harness.run();
    write(&mut harness, "ann@example.com");
    harness.get_all_by_label("Share").last().expect("in the dialog").click();
    harness.run();
    let ann = BTreeSet::from(["ann@example.com".to_owned()]);
    assert_eq!(sent_shares(&harness), Some(ann));
    let updating =
        |c: &Cmd| matches!(c, Cmd::Library(LibraryCmd::Family(job)) if job.albums.len() == 1);
    assert!(asked_for(&harness, updating));
    assert!(harness.state().app.library.shares.get("Trip").is_some_and(|share| share.can_add));
}

#[test]
fn typing_in_the_open_dialog_writes_addresses_and_leaves_the_photos() {
    let mut harness = harness(library_app());
    press(&mut harness, "Albums");
    harness.get_by_label("Trip   1").click_secondary();
    harness.run();
    press(&mut harness, "Share with family\u{2026}");
    let before = metas(&harness);
    harness.event(egui::Event::Text("px5@example.com".into()));
    shortcuts(&harness);
    harness.run();
    assert_eq!(harness.state().app.library.sharing.people, "px5@example.com");
    harness.get_by_label("Share \u{201c}Trip\u{201d} with family").click();
    harness.run();
    shortcuts(&harness);
    harness.run();
    assert_eq!(metas(&harness), before);
    assert!(harness.state().app.library.organising.ask.is_none());
}

#[test]
fn a_shared_album_says_so_and_can_stop_being_kept_shared() {
    let mut app = library_app();
    let people = BTreeSet::from(["ann@example.com".to_owned()]);
    app.library.shares.set("Trip", Share::new(people, false));
    let mut harness = harness(app);
    press(&mut harness, "Albums");
    harness.get_by_label("Trip (shared)   1").click_secondary();
    harness.run();
    press(&mut harness, "Stop keeping it shared");
    assert!(harness.state().app.library.shares.is_empty());
    press_tool(&mut harness, "Update shared albums");
    let notice = harness.state().app.library.notice.clone();
    assert_eq!(notice.as_deref(), Some("No albums are shared yet."));
}

#[test]
fn the_dialog_can_be_left_without_sharing() {
    let mut harness = harness(library_app());
    press(&mut harness, "Albums");
    harness.get_by_label("Trip   1").click_secondary();
    harness.run();
    press(&mut harness, "Share with family\u{2026}");
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().app.library.sharing.album, None);
    assert!(harness.state().app.library.shares.is_empty());
}
