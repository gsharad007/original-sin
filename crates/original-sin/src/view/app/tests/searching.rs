//! Searching one collection, and from there the whole library.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::Collection;

use super::{State, harness, library_app, press};
use crate::app::library::browse;

/// The album Trip, which holds a photo of 2024, searched for this.
fn trip_searched(text: &str) -> Harness<'static, State> {
    let mut app = library_app();
    for step in
        [browse::Msg::Show(Collection::Album("Trip".into())), browse::Msg::Search(text.to_owned())]
    {
        drop(app.library.on(step.into()));
    }
    harness(app)
}

#[test]
fn an_answer_says_where_it_was_looked_for() {
    let mut harness = trip_searched("how many photos in 2024");
    harness.get_by_label("Trip \u{b7} 1 photo");
    drop(harness.state_mut().app.library.on(browse::Msg::Show(Collection::All).into()));
    harness.run();
    harness.get_by_label("2 photos");
}

#[test]
fn what_an_album_does_not_hold_is_found_in_all_photos() {
    let mut harness = trip_searched("b.jpg");
    assert_eq!(harness.state().app.library.shown.len(), 0);
    press(&mut harness, "Search all photos");
    let library = &harness.state().app.library;
    assert_eq!((library.shown.len(), library.query.as_str()), (1, "b.jpg"));
    drop(harness.state_mut().app.library.on(browse::Msg::Search("no such".into()).into()));
    harness.run();
    assert!(harness.query_by_label("Search all photos").is_none(), "all were searched");
}
