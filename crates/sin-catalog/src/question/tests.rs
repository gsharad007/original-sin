//! Questions as people type them.

use sin_core::{ContentHash, Facts, LocalSecond, MediaKind, Place};
use time::Month;

use super::*;
use crate::albums::Relatives;
use crate::catalog::Catalog;
use crate::entry::{Entry, PlaceName};
use crate::meta::{Face, Meta};

/// Who is on each photo, where it was taken and when.
const PHOTOS: [(&[&str], (&str, &str), &str); 5] = [
    (&["Ada King", "Bo"], ("Rome", "Italy"), "2019:07:06 19:00:00"),
    (&["Bo", "Cy"], ("Rome", "Italy"), "2020:12:25 09:00:00"),
    (&["Bo", "Cy"], ("New York", "United States"), "2021:01:03 23:30:00"),
    (&["Ada King"], ("New York", "United States"), "2026:07:01 12:00:00"),
    (&[], ("Paris", "France"), "2026:12:20 12:00:00"),
];

fn photo(at: u8, (people, (city, country), taken): (&[&str], (&str, &str), &str)) -> Entry {
    let content = ContentHash::from_bytes([at; 32]);
    let kind = if at == 2 { MediaKind::Video } else { MediaKind::Photo };
    let name = format!("{at}.{}", if at == 2 { "mp4" } else { "jpg" });
    let local = LocalSecond::parse_exif(taken);
    let place = Place::try_new(1.0, 1.0, None);
    let facts = Facts { local, place, ..Facts::bare(name.into(), kind, content) };
    let face = |name: &&str| Face { name: (*name).to_owned(), area: None };
    let mut entry =
        Entry::new(facts, Meta { people: people.iter().map(face).collect(), ..Meta::default() });
    entry.place_name = Some(PlaceName { city: city.into(), country: country.into() }.into());
    entry
}

pub(super) fn catalog() -> Catalog {
    let mut albums = Albums::default();
    let bo = Relatives { children: "Cy".into(), ..Relatives::default() };
    albums.relate("Bo", &bo);
    let cy = Relatives { born: "2015-06-14".into(), parents: "Bo".into(), ..Relatives::default() };
    albums.relate("Cy", &cy);
    albums.add("Rome trip", [std::path::Path::new("0.jpg")]);
    let photos = PHOTOS.into_iter().zip(0..).map(|(photo, at)| self::photo(at, photo));
    Catalog::new(photos.collect(), albums)
}

/// The question read on 24 December 2026, a Thursday.
pub(super) fn asked(text: &str) -> Option<Question> {
    loosely(text).filter(|question| question.sure)
}

fn loosely(text: &str) -> Option<Question> {
    let catalog = catalog();
    let today = Date::from_calendar_date(2026, Month::December, 24).expect("a day");
    let known =
        Known { today, overview: &catalog.overview(), albums: &catalog.albums, describing: false };
    read(text, &known)
}

fn search(text: &str) -> String {
    asked(text).map_or_else(|| "(as typed)".to_owned(), |question| question.search)
}

fn all_read_as(cases: &[(&str, &str)]) {
    for (text, wanted) in cases {
        assert_eq!(search(text), *wanted, "{text}");
        assert_eq!(crate::Query::parse(wanted).words().find([':', '@', '>']), None, "{wanted}");
    }
}

#[test]
fn people_places_and_things_are_told_apart() {
    all_read_as(&[
        ("photos of Ada at the beach", "@\"ada king\" beach"),
        ("show me pictures of Ada King and Bo in New York", "@\"ada king\" @bo place:\"new york\""),
        ("videos in Italy", "is:video place:italy"),
        ("photos of dogs or cats", "(dogs OR dog) OR (cats OR cat)"),
        ("photos without people", "-is:people"),
        ("photos of Cy without Bo in Rome", "@cy -@bo place:rome"),
        (
            "the best photos from the Rome trip album",
            "(is:fav OR is:picked OR rating>=4) album:\"rome trip\"",
        ),
        ("children of Bo", "children:bo"),
        ("photos of Cy's parents", "parents:cy"),
        ("is:fav #Kids last year", "is:fav #Kids date:2025-01-01..2025-12-31"),
        ("photos of Bo not \"New hat\", IMG_1.jpg", "@bo -\"New hat\", img_1.jpg"),
    ]);
}

#[test]
fn stretches_of_time_are_worked_out_from_today() {
    all_read_as(&[
        ("beach yesterday", "beach date:2026-12-23"),
        ("last week", "date:2026-12-14..2026-12-20"),
        ("last weekend", "date:2026-12-19..2026-12-20"),
        ("this month", "date:2026-12-01..2026-12-31"),
        ("last 3 months", "date:2026-09-25..2026-12-24"),
        ("three years ago", "date:2023-01-01..2023-12-31"),
        ("last summer", "date:2026-06-01..2026-08-31"),
        ("last winter", "date:2025-12-01..2026-02-28"),
        ("last christmas", "date:2025-12-24..2025-12-26"),
        ("in June 2019", "date:2019-06-01..2019-06-30"),
        ("photos summer 2019", "date:2019-06-01..2019-08-31"),
        ("on 14 June 2019", "date:2019-06-14"),
        ("in the 80s", "date:1980-01-01..1989-12-31"),
        ("between 2015 and 2018", "date:2015-01-01..2018-12-31"),
        ("since March 2020", "after:2020-03-01"),
        ("after 2019", "after:2020-01-01"),
        ("before last summer", "before:2026-06-01"),
        ("until 2010", "before:2011-01-01"),
        ("christmas 2019 in Rome", "date:2019-12-24..2019-12-26 place:rome"),
    ]);
}

#[test]
fn times_that_come_again_are_found_in_every_year() {
    all_read_as(&[
        ("in june", "month:6"),
        ("beach in winter", "beach (month:12 OR month<=2)"),
        ("photos of Bo at christmas", "@bo month:12 day:24..26"),
        ("on new year's eve", "month:12 day:31"),
        ("on sundays", "weekday:7"),
        ("Rome in the evening", "place:rome hour:18..22"),
        ("photos may 2020", "date:2020-05-01..2020-05-31"),
    ]);
}

#[test]
fn an_age_becomes_the_days_someone_was_so_old() {
    all_read_as(&[
        ("Cy when he was 5", "@cy date:2020-06-14..2021-06-13"),
        ("photos when Cy was five years old", "@cy date:2020-06-14..2021-06-13"),
        ("Cy aged 6 months", "@cy date:2015-12-14..2016-01-13"),
        ("Cy as a baby in Rome", "@cy date:2015-06-14..2016-12-13 place:rome"),
        ("Cy's birthday", "month:6 day:14"),
        ("Cy's 5th birthday", "date:2020-06-14"),
    ]);
    let unknown = asked("Ada when she was 5").expect("a question");
    assert_eq!(
        (unknown.search.as_str(), unknown.unborn.as_deref()),
        ("@\"ada king\"", Some("ada king"))
    );
}

#[test]
fn a_description_keeps_its_words_as_they_stand() {
    let (catalog, albums) = (catalog(), Albums::default());
    let today = Date::from_calendar_date(2026, Month::December, 24).expect("a day");
    let known = Known { today, overview: &catalog.overview(), albums: &albums, describing: true };
    let read = read("photos of two dogs running in Rome", &known).map(|asked| asked.search);
    assert_eq!(read.as_deref(), Some("two dogs running place:rome"));
}

#[test]
fn words_that_ask_nothing_stay_a_plain_search() {
    for text in [
        "",
        "beach",
        "beach sunset",
        "ada",
        "summer 2019",
        "rome 2019",
        "photos",
        "#kids is:fav",
        "\"last summer\"",
        "march",
        "beach OR lake",
        "best man",
    ] {
        assert_eq!(asked(text), None, "{text}");
    }
    assert_eq!(loosely(""), None);
}

#[test]
fn a_loose_reading_is_there_for_words_that_find_nothing() {
    for (text, search) in [
        ("summer 2019", "date:2019-06-01..2019-08-31"),
        ("rome 2019", "place:rome date:2019-01-01..2019-12-31"),
        ("Ada dogs", "@\"ada king\" (dogs OR dog)"),
    ] {
        assert_eq!(loosely(text).map(|asked| asked.search).as_deref(), Some(search), "{text}");
    }
}
