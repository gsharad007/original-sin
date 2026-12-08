//! Events: runs of photos taken close together, listed by year.

use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Collection};

use super::harness;
use crate::app::App;
use crate::app::library::testing::entry;

/// A party of five photos one afternoon and a lone photo the next day.
fn party() -> App {
    let mut photos: Vec<_> = ["13:00", "14:10", "15:00", "17:30", "19:45"]
        .iter()
        .enumerate()
        .map(|(n, at)| entry(&format!("party/{n}.jpg"), &format!("2024:06:01 {at}:00")))
        .collect();
    photos.push(entry("alone.jpg", "2024:06:03 09:00:00"));
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(photos, Albums::default()), None);
    app
}

#[test]
fn events_are_listed_under_their_year_and_browsed() {
    let mut harness = harness(party());
    harness.get_by_label("Events (1)").click();
    harness.run();
    harness.get_by_label("2024 (1)").click();
    harness.run();
    harness.get_by_label("1 Jun   5").click();
    harness.run();
    let shown = &harness.state().app.library;
    assert!(matches!(shown.collection, Collection::Event(..)));
    assert_eq!(shown.shown.len(), 5);
}

#[test]
fn an_empty_list_says_what_makes_an_event() {
    let mut app = party();
    app.library.adopt(Catalog::new(Vec::new(), Albums::default()), None);
    let mut harness = harness(app);
    harness.get_by_label("Events (0)").click();
    harness.run();
    harness.get_by_label("Five or more photos taken within hours of each other make an event.");
}
