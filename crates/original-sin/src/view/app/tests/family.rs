//! Sharing albums with family: the album's menu, the dialog, and updating
//! from the Tools menu.

use std::collections::BTreeSet;

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::shares::Share;

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::Cmd as LibraryCmd;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn sent_shares(harness: &Harness<'static, State>) -> Option<BTreeSet<String>> {
    harness.state().sent.iter().find_map(|command| match command {
        Cmd::Library(LibraryCmd::SaveShares { shares, .. }) => {
            shares.get("Trip").map(|share| share.people.clone())
        }
        _ => None,
    })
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
    harness.get_by_label("Trip   1").click_secondary();
    harness.run();
    press(&mut harness, "Share with family\u{2026}");
    harness.get_by_label("Share \u{201c}Trip\u{201d} with family");
    harness.get_by_label("They may add photos of their own").click();
    harness.run();
    write(&mut harness, "ann@example.com");
    press(&mut harness, "Share");
    let ann = BTreeSet::from(["ann@example.com".to_owned()]);
    assert_eq!(sent_shares(&harness), Some(ann));
    let updating =
        |c: &Cmd| matches!(c, Cmd::Library(LibraryCmd::Family(job)) if job.albums.len() == 1);
    assert!(harness.state().sent.iter().any(updating));
    assert!(harness.state().app.library.shares.get("Trip").is_some_and(|share| share.can_add));
}

#[test]
fn a_shared_album_says_so_and_can_stop_being_kept_shared() {
    let mut app = library_app();
    let people = BTreeSet::from(["ann@example.com".to_owned()]);
    app.library.shares.set("Trip", Share::new(people, false));
    let mut harness = harness(app);
    harness.get_by_label("Trip   1   shared").click_secondary();
    harness.run();
    press(&mut harness, "Stop keeping it shared");
    assert!(harness.state().app.library.shares.is_empty());
    press(&mut harness, "Tools");
    press(&mut harness, "Update shared albums");
    let notice = harness.state().app.library.notice.clone();
    assert_eq!(notice.as_deref(), Some("No albums are shared yet."));
}

#[test]
fn the_dialog_can_be_left_without_sharing() {
    let mut harness = harness(library_app());
    harness.get_by_label("Trip   1").click_secondary();
    harness.run();
    press(&mut harness, "Share with family\u{2026}");
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().app.library.sharing.album, None);
    assert!(harness.state().app.library.shares.is_empty());
}
