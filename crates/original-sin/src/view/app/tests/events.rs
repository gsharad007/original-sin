//! Events: runs of photos taken close together, listed newest first.

use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog};

use super::{app_of, browses_five, harness, press};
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

    app_of(photos)
}

#[test]
fn events_are_listed_and_browsed() {
    let mut harness = harness(party());
    press(&mut harness, "Events");
    browses_five(&mut harness, "1 Jun 2024   5");
}

#[test]
fn with_no_events_the_tab_says_what_fills_it() {
    let mut app = party();
    app.library.adopt(Catalog::new(Vec::new(), Albums::default()), None);
    let mut harness = harness(app);
    harness.get_by_label("No dated photos yet.");
    press(&mut harness, "Events");
    harness.get_by_label("Photos taken close together show here.");
}
