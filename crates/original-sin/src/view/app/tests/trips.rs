//! Trips: days away from home, listed by year and named by where they went.

use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Collection, Entry, PlaceName};
use sin_core::Place;

use super::harness;
use crate::app::App;
use crate::app::library::testing::entry;

fn placed(name: &str, when: &str, (latitude, longitude): (f64, f64), town: &str) -> Entry {
    let mut photo = entry(name, when);
    photo.facts.place = Place::try_new(latitude, longitude, None);
    photo.place_name = Some(PlaceName { city: town.into(), country: "Somewhere".into() });
    photo
}

/// Three weeks of photos at home in London, then five in Lisbon in June.
fn travelled() -> App {
    let london = (51.5072, -0.1276);
    let mut photos: Vec<Entry> = (1..=21)
        .map(|day| {
            placed(
                &format!("home/{day}.jpg"),
                &format!("2024:05:{day:02} 12:00:00"),
                london,
                "London",
            )
        })
        .collect();
    photos.extend((0..5).map(|n| {
        let when = format!("2024:06:0{} 1{n}:00:00", 3 + n / 3);
        placed(&format!("lisbon/{n}.jpg"), &when, (38.7223, -9.1393), "Lisbon")
    }));
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(photos, Albums::default()), None);
    app
}

#[test]
fn trips_are_listed_under_their_year_by_name_and_browsed() {
    let mut harness = harness(travelled());
    harness.get_by_label("Trips (1)").click();
    harness.run();
    harness.get_by_label_contains("2024 (1)").click();
    harness.run();
    harness.get_by_label("Lisbon \u{b7} 3\u{2013}4 Jun   5").click();
    harness.run();
    let shown = &harness.state().app.library;
    assert!(matches!(shown.collection, Collection::Event(..)));
    assert_eq!(shown.shown.len(), 5);
}

#[test]
fn with_no_places_there_is_no_trips_section() {
    let mut app = travelled();
    let unplaced =
        (1..=9).map(|day| entry(&format!("{day}.jpg"), &format!("2024:05:0{day} 12:00:00")));
    app.library.adopt(Catalog::new(unplaced.collect(), Albums::default()), None);
    let harness = harness(app);
    assert!(harness.query_by_label_contains("Trips").is_none());
}
