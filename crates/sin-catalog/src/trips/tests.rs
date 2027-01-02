use super::*;
use crate::testing::taken_at;
use crate::timeline;

const HOUR: i64 = 3_600;
/// 2023-01-02 12:00 by the camera's clock.
const JANUARY: i64 = 1_672_660_800;

const LONDON: (f64, f64, &str, &str) = (51.5072, -0.1276, "London", "United Kingdom");
const LISBON: (f64, f64, &str, &str) = (38.7223, -9.1393, "Lisbon", "Portugal");
const PORTO: (f64, f64, &str, &str) = (41.1579, -8.6291, "Porto", "Portugal");
const MADRID: (f64, f64, &str, &str) = (40.4168, -3.7038, "Madrid", "Spain");
const YORK: (f64, f64, &str, &str) = (53.9590, -1.0815, "York", "United Kingdom");
const LEEDS: (f64, f64, &str, &str) = (53.8008, -1.5491, "Leeds", "United Kingdom");
const PARIS: (f64, f64, &str, &str) = (48.8566, 2.3522, "Paris", "France");

type Town = (f64, f64, &'static str, &'static str);

fn photo(at: i64, town: Option<Town>, named: bool) -> Entry {
    let mut entry = taken_at(at);
    entry.facts.place = town.and_then(|(lat, lon, ..)| Place::try_new(lat, lon, None));
    entry.place_name = town.filter(|_| named).map(|(_, _, city, country)| {
        PlaceName { city: city.into(), country: country.into() }.into()
    });
    entry
}

/// A photo at home each day for `days` days from `from`.
fn at_home(from: i64, days: i64, home: Town) -> Vec<Entry> {
    (0..days).map(|day| photo(from + day * DAY, Some(home), true)).collect()
}

/// Photos every three hours from `from`, `count` of them, at `town`.
fn away(from: i64, count: i64, town: Town) -> Vec<Entry> {
    (0..count).map(|n| photo(from + n * 3 * HOUR, Some(town), true)).collect()
}

fn trips(parts: &[Vec<Entry>]) -> Vec<Trip> {
    let entries = parts.concat();
    find(&entries, &timeline::of(&entries))
}

#[test]
fn days_away_from_home_are_a_trip_named_where_they_went() {
    let found = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 8, LISBON),
        vec![photo(JANUARY + 30 * DAY + HOUR, None, false)],
        at_home(JANUARY + 40 * DAY, 5, LONDON),
    ]);
    let [trip] = &found[..] else { panic!("one trip: {found:?}") };
    assert_eq!(trip.name.as_deref(), Some("Lisbon"));
    assert_eq!(trip.count, 9);
    assert!((1_550..1_600).contains(&trip.farthest_km), "{}", trip.farthest_km);
    assert_eq!((trip.days(), trip.year()), ("1\u{2013}2 Feb".to_owned(), 2023));
    assert_eq!(trip.title(), "1\u{2013}2 Feb 2023");
}

#[test]
fn neither_a_virtual_copy_nor_a_photo_thrown_away_counts() {
    let lisbon = away(JANUARY + 30 * DAY, 8, LISBON);
    let copied = lisbon[0].copied(1, crate::Meta::default());
    let mut thrown = lisbon[0].clone();
    thrown.facts.path = ".trashed-1744119046-a.jpg".into();
    let found = trips(&[at_home(JANUARY, 20, LONDON), lisbon, vec![copied, thrown]]);
    assert_eq!(found.iter().map(|trip| trip.count).collect::<Vec<_>>(), [8]);
}

#[test]
fn a_trip_takes_in_its_whole_first_and_last_days_up_to_a_photo_at_home() {
    let morning = JANUARY + 30 * DAY - 6 * HOUR;
    let found = trips(&[
        at_home(JANUARY, 20, LONDON),
        vec![photo(morning - HOUR, Some(LONDON), true), photo(morning, None, false)],
        away(JANUARY + 30 * DAY, 5, LISBON),
    ]);
    let [trip] = &found[..] else { panic!("one trip: {found:?}") };
    assert_eq!((trip.first, trip.count), (morning - HOUR + 1, 6));
    assert_eq!(trip.last, (JANUARY + 31 * DAY).div_euclid(DAY) * DAY + DAY - 1);
}

#[test]
fn trips_with_no_photo_at_home_between_are_parted_by_days_without_photos() {
    let found = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 5, LISBON),
        away(JANUARY + 40 * DAY, 5, MADRID),
    ]);
    let names: Vec<_> = found.iter().map(|t| t.name.as_deref()).collect();
    assert_eq!(names, [Some("Lisbon"), Some("Madrid")]);
}

#[test]
fn a_photo_at_home_ends_a_trip() {
    let found = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 5, LISBON),
        vec![photo(JANUARY + 31 * DAY + 12 * HOUR, Some(LONDON), true)],
        away(JANUARY + 32 * DAY, 5, LISBON),
    ]);
    assert_eq!(found.len(), 2);
}

#[test]
fn a_few_photos_away_are_no_trip() {
    let few = trips(&[at_home(JANUARY, 20, LONDON), away(JANUARY + 30 * DAY, 4, LISBON)]);
    assert_eq!(few, []);
    let lone = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 1, LISBON),
        (0..6).map(|n| photo(JANUARY + 30 * DAY + n * 60, None, false)).collect(),
    ]);
    assert_eq!(lone, []);
}

#[test]
fn home_follows_a_move_year_by_year() {
    let next_year = JANUARY + 365 * DAY;
    let found = trips(&[
        at_home(JANUARY, 30, LONDON),
        at_home(next_year, 30, PARIS),
        away(next_year + 60 * DAY, 6, LONDON),
    ]);
    let [trip] = &found[..] else { panic!("one trip: {found:?}") };
    assert_eq!((trip.name.as_deref(), trip.year()), (Some("London"), 2024));
}

#[test]
fn a_trip_across_borders_is_named_by_its_countries() {
    let found = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 4, LISBON),
        away(JANUARY + 31 * DAY, 6, MADRID),
        away(JANUARY + 32 * DAY, 2, PARIS),
    ]);
    assert_eq!(found[0].name.as_deref(), Some("Spain, Portugal & France"));
}

#[test]
fn a_trip_around_a_country_is_named_by_it_abroad_and_by_two_towns_at_home() {
    let abroad = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 3, LISBON),
        away(JANUARY + 31 * DAY, 3, PORTO),
    ]);
    assert_eq!(abroad[0].name.as_deref(), Some("Portugal"));
    let at_home_country = trips(&[
        at_home(JANUARY, 20, LONDON),
        away(JANUARY + 30 * DAY, 3, YORK),
        away(JANUARY + 31 * DAY, 3, LEEDS),
    ]);
    assert_eq!(at_home_country[0].name.as_deref(), Some("Leeds & York"));
}

#[test]
fn a_trip_before_places_are_named_has_no_name() {
    let unnamed: Vec<Entry> =
        (0..5).map(|n| photo(JANUARY + 30 * DAY + n * HOUR, Some(LISBON), false)).collect();
    let found = trips(&[at_home(JANUARY, 20, LONDON), unnamed]);
    assert_eq!(found[0].name, None);
}

#[test]
fn a_library_with_no_places_has_no_trips() {
    let found = trips(&[(0..50).map(|n| photo(JANUARY + n * DAY, None, false)).collect()]);
    assert_eq!(found, []);
    assert_eq!(listed(&[]), "");
}
