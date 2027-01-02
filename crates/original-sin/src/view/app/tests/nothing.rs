//! Lists with nothing in them that only fill once the photos have been
//! looked at.

use sin_catalog::Quality;

use super::*;
use crate::app::Cmd;
use crate::app::library::judging;

/// Shows the list on the left under this label.
fn listed(app: App, label: &str) -> Harness<'static, State> {
    let mut harness = harness(app);
    press(&mut harness, label);
    harness
}

#[test]
fn a_list_never_looked_for_says_so_and_offers_to_look() {
    for (label, why) in [
        ("Blurry   0", "Not all photos have been checked for blur yet."),
        ("Eyes shut   0", "Not all photos have been checked for shut eyes yet."),
    ] {
        let mut harness = listed(idle_app(), label);
        harness.get_by_label(why);
        press(&mut harness, "Check them now");
        assert!(asked_for(&harness, |c| matches!(c, Cmd::Library(lib::Cmd::Judge(_)))));
        harness.get_by_label("Nothing so far. The photos are being checked now.");
        harness.get_by_label("Show all photos");
    }
}

#[test]
fn copies_are_looked_for_from_their_empty_list() {
    let mut harness = listed(idle_app(), "Copies and look-alikes");
    harness.get_by_label("No exact copies. Not all photos have been checked for look-alikes yet.");
    press(&mut harness, "Check them now");
    assert!(asked_for(&harness, |c| matches!(c, Cmd::Library(lib::Cmd::Analyse { .. }))));
}

#[test]
fn once_looked_for_an_empty_list_says_there_are_none() {
    let mut app = idle_app();
    let entries = app.library.catalog.entries().iter();
    let sharp = Quality { sharpness: 90, faces: 0, eyes_closed: 0 };
    let found: Vec<_> = entries.map(|entry| (entry.facts.content, sharp)).collect();
    let mut qualities = app.library.qualities.clone();
    qualities.extend(found);
    app.library.tasks.start(Kind::Judging, 0);
    drop(app.library.on(judging::Msg::Done(Ok(qualities)).into()));
    let mut harness = listed(app, "Blurry   0");
    harness.get_by_label("No photo looks blurry.");
    press(&mut harness, "Eyes shut   0");
    harness.get_by_label("No eyes are shut.");
    press(&mut harness, "Bursts   0");
    harness.get_by_label("No photos were taken in quick runs.");
    press(&mut harness, "Show all photos");
    assert_eq!(harness.state().app.library.collection, Collection::All);
}
