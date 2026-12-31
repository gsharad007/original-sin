//! Trips: days away from home, listed newest first and named by where they went.

use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Entry, PlaceName};
use sin_core::Place;

use super::{app_of, browses_five, harness, press};
use crate::app::App;
use crate::app::library::testing::entry;

fn placed(name: &str, when: &str, (latitude, longitude): (f64, f64), town: &str) -> Entry {
    let mut photo = entry(name, when);
    photo.facts.place = Place::try_new(latitude, longitude, None);
    photo.place_name = Some(PlaceName { city: town.into(), country: "Somewhere".into() }.into());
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

    app_of(photos)
}

#[test]
fn trips_are_listed_by_name_and_browsed() {
    let mut harness = harness(travelled());
    press(&mut harness, "Trips");
    browses_five(&mut harness, "Lisbon \u{b7} 3\u{2013}4 Jun 2024   5");
}

#[test]
fn with_no_places_the_trips_say_what_fills_them() {
    let mut app = travelled();
    let unplaced =
        (1..=9).map(|day| entry(&format!("{day}.jpg"), &format!("2024:05:0{day} 12:00:00")));
    app.library.adopt(Catalog::new(unplaced.collect(), Albums::default()), None);
    let mut harness = harness(app);
    press(&mut harness, "Trips");
    harness.get_by_label("Days away from home show here.");
}
