//! Restoring from a backup: from the Library menu, and from the screens
//! that show when there is no library to open.

use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use sin_backup::{Found, Lot};

use super::reach::lettered_over;
use super::{State, app_of, harness, idle_app, press, show_tool, tool};
use crate::app::library::{Status, backup::Place};
use crate::app::restore::{Cmd, End, Look, Msg, Route};
use crate::app::tasks::{self, Kind};
use crate::app::{App, Cmd as AppCmd};

const RESTORE: &str = "Restore from a backup\u{2026}";

fn lot(files: usize) -> Lot {
    let named = (0..files).map(|n| PathBuf::from(format!("{n}.jpg")));
    Lot { files: named.collect(), bytes: 1 << 20 }
}

fn sent<'a>(harness: &'a Harness<'static, State>) -> Vec<&'a Cmd> {
    let sent = harness.state().sent.iter();
    sent.filter_map(|command| match command {
        AppCmd::Restore(command) => Some(command),
        _ => None,
    })
    .collect()
}

/// A library that has a backup.
fn backed_up() -> Harness<'static, State> {
    let mut app = idle_app();
    app.merge = crate::model::Model::default();
    drop(app.merge.step(crate::model::Msg::Picked(crate::model::Side::Library, "/lib".into())));
    app.library.backups.add("/lib".into(), Place { folder: "/disk/kept".into(), last: None });
    harness(app)
}

/// Opens the dialog over the library, which compares it with its backup.
fn open(harness: &mut Harness<'static, State>) {
    show_tool(harness, RESTORE);
    tool(harness, RESTORE).expect("tool").click();
    drawn(harness);
}

fn comparing() -> Harness<'static, State> {
    let mut harness = backed_up();
    open(&mut harness);
    harness
}

/// Draws a few frames, as the bar of work under way never comes to rest.
fn drawn(harness: &mut Harness<'static, State>) {
    harness.run_steps(4);
}

fn look(deep: bool) -> Look {
    Look { route: Route { backup: "/disk/kept".into(), library: "/lib".into() }, deep }
}

fn hear(harness: &mut Harness<'static, State>, deep: bool, found: Result<Found, String>) {
    let msg = Msg::Compared(look(deep), found.map(Some));
    drop(harness.state_mut().app.step(msg.into()));
    harness.run();
}

fn differing() -> Found {
    Found { missing: lot(14), changed: lot(1), same: 1200, known: true, ..Found::default() }
}

#[test]
fn what_is_missing_is_counted_and_brought_back_only_when_agreed_to() {
    let mut harness = comparing();
    assert_eq!(sent(&harness), [&Cmd::Compare(look(false))]);
    harness.get_by_label("Comparing the two. Nothing is copied yet.");
    hear(&mut harness, false, Ok(differing()));
    harness.get_by_label("Missing from the library: 14 files, 1.0 MB");
    harness.get_by_label_contains("1,200 files are the same");
    harness.get_by_label_contains("ones you deleted on purpose");
    harness.get_by_label("Copies 14 files, 1.0 MB");
    press(&mut harness, "Changed since the backup: 1 file, 1.0 MB");
    harness.get_by_label("Copies 15 files, 2.0 MB");
    assert_eq!(sent(&harness).len(), 1, "nothing is copied yet");
    harness.get_by_label("Bring back").click();
    drawn(&mut harness);
    assert!(matches!(sent(&harness).last(), Some(Cmd::BringBack { order, .. })
            if (order.missing.len(), order.replacing.len()) == (14, 1)));
    assert!(harness.query_by_label("Bring back").is_none());
}

#[test]
fn a_stopped_comparison_says_so_and_is_made_again_when_asked() {
    let mut harness = comparing();
    drop(harness.state_mut().app.step(Msg::Compared(look(false), Ok(None)).into()));
    harness.run();
    harness.get_by_label("Stopped before the two were compared.");
    assert_eq!(sent(&harness).len(), 1, "only as the dialog opened");
    harness.get_by_label("Compare again").click();
    drawn(&mut harness);
    assert_eq!(sent(&harness).len(), 2);
    assert_eq!(sent(&harness).last(), Some(&&Cmd::Compare(look(false))));
}

#[test]
fn damage_is_looked_for_when_asked() {
    let mut harness = comparing();
    hear(&mut harness, false, Ok(differing()));
    harness.get_by_label("Look for damaged files").click();
    drawn(&mut harness);
    assert_eq!(sent(&harness).last(), Some(&&Cmd::Compare(look(true))));
    hear(&mut harness, true, Ok(Found { damaged: lot(2), ..differing() }));
    harness.get_by_label("Damaged: 2 files, 1.0 MB");
    harness.get_by_label_contains("which may be the backup's");
}

#[test]
fn what_is_out_of_the_ordinary_is_told_before_agreeing() {
    let mut harness = comparing();
    let odd = Found {
        away: vec!["/disk two".into()],
        unread: vec![("x".into(), "bad".into())],
        ..Found::default()
    };
    hear(&mut harness, false, Ok(odd));
    for told in ["Is it the right folder?", "Not there now: /disk two.", "1 file could not be read"]
    {
        assert!(harness.query_by_label_contains(told).is_some(), "{told}");
    }
    assert!(harness.get_by_label("Bring back").accesskit_node().is_disabled());
    drop(harness.state_mut().app.step(Msg::Picked(End::Backup, "/other".into()).into()));
    drawn(&mut harness);
    let route = Route { backup: "/other".into(), library: "/lib".into() };
    let refused = Msg::Compared(Look { route, deep: false }, Err("It is not there.".into()));
    drop(harness.state_mut().app.step(refused.into()));
    harness.run();
    harness.get_by_label("It is not there.");
}

#[test]
fn nothing_moves_as_the_answers_come_in() {
    let mut harness = comparing();
    let places = |harness: &Harness<'static, State>| {
        ["Backup\u{2026}", "Library\u{2026}", "Bring back", "Cancel"]
            .map(|label| harness.get_by_label(label).rect())
    };
    let before = places(&harness);
    drop(harness.state_mut().app.step(tasks::Msg::Progress(Kind::Restore, 3, 9).into()));
    harness.run();
    harness.get_by_label("3 of 9 files");
    assert_eq!(places(&harness), before);
    hear(&mut harness, false, Ok(differing()));
    assert_eq!(places(&harness), before);
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().app.restore, None);
}

#[test]
fn every_control_has_letters() {
    let compared = |harness: &mut Harness<'static, State>| {
        open(harness);
        hear(harness, false, Ok(differing()));
    };
    lettered_over(&mut backed_up(), compared, "in the restore dialog");
}

#[test]
fn a_library_found_empty_can_be_restored_from_where_its_photos_were() {
    let mut harness = harness(app_of(Vec::new()));
    harness.get_by_label("No photos here yet.");
    press(&mut harness, RESTORE);
    assert!(harness.state().app.restore.is_some());
}

#[test]
fn a_lost_or_first_library_can_be_restored_from_its_screen() {
    for status in [Status::Closed, Status::Failed("gone".into())] {
        let mut app = App::default();
        app.library.status = status;
        let mut harness = harness(app);
        press(&mut harness, RESTORE);
        harness.get_by_label_contains("Choose the folder your backup is in");
        press(&mut harness, "Backup\u{2026}");
        assert_eq!(sent(&harness), [&Cmd::PickFolder(End::Backup)]);
    }
}
