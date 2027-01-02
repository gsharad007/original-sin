use sin_core::{Place, UtcSecond};

use super::*;
use crate::app::library::Field;
use crate::app::library::testing::{entry, library, opened};
use crate::app::library::tools::Msg;

/// A phone's timeline: in Barcelona, two hours ahead of universal time,
/// from 9 to noon on the day the test photos are taken.
const TIMELINE: &str = concat!(
    r#"{"semanticSegments": [
    {"startTime": "2024-03-01T09:00:00.000+02:00", "endTime": "2024-03-01T12:00:00.000+02:00",
        "visit": {"topCandidate": {"placeLocation": {"latLng": "41.4036"#,
    "\u{b0}",
    r#", 2.1744"#,
    "\u{b0}",
    r#""}}}}]}"#
);

fn timeline() -> Track {
    sin_catalog::history::parse(TIMELINE.as_bytes()).expect("a timeline")
}

fn barcelona() -> Place {
    Place::try_new(41.4036, 2.1744, None).expect("place")
}

fn geotag(library: &mut Library, track: Track) -> Vec<Cmd> {
    drop(library.tool(Msg::Track(Ok(track))));
    library.tool(Msg::ApplyTrack)
}

#[test]
fn with_no_clock_typed_photos_are_put_on_the_clocks_the_history_recorded() {
    let mut library = library(&["a.jpg"]);
    let commands = geotag(&mut library, timeline());
    assert!(matches!(&commands[..], [Cmd::Write { items, .. }] if items.len() == 1));
    assert_eq!(library.catalog.entries()[0].meta.place, Some(barcelona()));
    assert_eq!(library.notice.as_deref(), Some("Placed 1 photo from the track."));
}

/// Checks that the track places nothing with a clock typed that is five
/// hours behind.
fn assert_not_placed_by_clock(library: &mut Library) {
    *library.draft_mut(Field::Clock) = "-5".into();
    assert_eq!(geotag(library, timeline()), Vec::<Cmd>::new());
    assert_eq!(library.catalog.entries()[0].meta.place, None);
}

#[test]
fn a_clock_typed_wins_over_what_the_history_recorded() {
    let mut library = library(&["a.jpg"]);
    assert_not_placed_by_clock(&mut library);
    assert_eq!(
        library.notice.as_deref(),
        Some("Placed 0 photos from the track. 1 were taken where it does not reach.")
    );
}

/// A library of one photo that knows its universal time, taken when its own
/// clock said `taken`.
fn knowing_utc(taken: &str) -> Library {
    let mut photo = entry("a.jpg", taken);
    photo.facts.utc = Some(UtcSecond::from_unix(1_709_280_000));
    opened(vec![photo])
}

#[test]
fn a_photo_that_knows_its_universal_time_is_placed_by_it() {
    let mut library = knowing_utc("2024:03:01 23:30:00");
    drop(geotag(&mut library, timeline()));
    assert_eq!(library.catalog.entries()[0].meta.place, Some(barcelona()));
}

#[test]
fn a_clock_typed_wins_over_the_universal_time_of_a_photo() {
    let mut library = knowing_utc("2024:03:01 10:00:00");
    assert_not_placed_by_clock(&mut library);
}

#[test]
fn photos_that_have_a_place_keep_it() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    let home = Place::try_new(51.5, -0.12, None).expect("place");
    drop(library.catalog.apply(&[0], &Edit::Place(Some(home))));
    drop(geotag(&mut library, timeline()));
    assert_eq!(library.catalog.entries()[0].meta.place, Some(home));
    assert!(library.notice.as_deref().is_some_and(|n| n.contains("1 had a place already")));
}

#[test]
fn a_loaded_history_says_what_it_holds_and_when() {
    let mut library = library(&["a.jpg"]);
    drop(library.tool(Msg::Track(Ok(timeline()))));
    assert_eq!(
        library.notice.as_deref(),
        Some("Loaded 0 points and 1 place stayed at from 2024. Choose photos and press Geotag.")
    );
    let two_years = r#"{"locations": [
            {"latitudeE7": 10, "longitudeE7": 10, "timestamp": "2019-05-01T10:00:00Z"},
            {"latitudeE7": 20, "longitudeE7": 20, "timestamp": "2023-05-01T10:00:00Z"}]}"#;
    let track = sin_catalog::history::parse(two_years.as_bytes()).expect("records");
    assert_eq!(loaded(&track), "Loaded a track of 2 points from 2019 to 2023.");
}

#[test]
fn camera_clocks_are_typed_in_hours() {
    assert_eq!(typed_clock(" 2 "), Some(7_200));
    assert_eq!(typed_clock("-5,5"), Some(-19_800));
    assert_eq!(typed_clock("99"), Some(86_400));
    assert_eq!(seconds_as_i64(-1e12), -86_400);
    assert_eq!((typed_clock(""), typed_clock("soon"), typed_clock("NaN")), (None, None, None));
}

#[test]
fn a_track_places_all_that_is_shown_or_the_two_or_more_chosen() {
    let placed = |chosen: usize| {
        let names = ["a.jpg", "b.jpg", "c.jpg"];
        let mut library = opened(names.map(|name| entry(name, "2024:03:01 10:00:00")).into());
        library.selected = library.shown.iter().rev().take(chosen).copied().collect();
        let commands = geotag(&mut library, timeline());
        let [Cmd::Write { items, .. }] = &commands[..] else { panic!("{commands:?}") };
        items.len()
    };
    assert_eq!([0, 1, 2, 3].map(placed), [3, 3, 2, 3]);
}
