use sin_core::{Camera, ContentHash, Facts, LocalSecond, MediaKind, Place, VisualHash};

use super::*;
use crate::entry::PlaceName;
use std::collections::BTreeSet;

use crate::meta::{Edit, Face, Flag, Meta, Rating};
use crate::places::Gazetteer;
use crate::quality::Quality;
use crate::query::Query;

fn entry(path: &str, when: Option<&str>, meta: Meta) -> Entry {
    let size = u8::try_from(path.len()).unwrap_or(0);
    let content = ContentHash::from_bytes([size; 32]);
    let facts = Facts {
        local: when.and_then(LocalSecond::parse_exif),
        bytes: u64::from(size),
        ..Facts::bare(PathBuf::from(path), MediaKind::Photo, content)
    };
    Entry::new(facts, meta)
}

fn paris() -> Entry {
    let meta = Meta {
        favorite: true,
        rating: Rating::new(5).expect("rating"),
        tags: Tag::parse("Places/France").into_iter().collect(),
        people: vec![Face { name: "Ada".into(), area: None }],
        place: Place::try_new(48.85, 2.35, None),
        ..Meta::default()
    };
    let mut paris = entry("2023/paris.jpg", Some("2023:05:14 10:00:00"), meta);
    paris.place_name = Some(PlaceName { city: "Paris".into(), country: "France".into() }.into());
    paris.facts.camera = Camera::parse("Pixel");
    paris
}

fn catalog() -> Catalog {
    let flagged = |flag| Meta { flag, ..Meta::default() };
    let rome = entry("2023/sub/rome.jpg", Some("2023:06:01 10:00:00"), flagged(Flag::Picked));
    let old = entry("2019/old.jpg", Some("2019:05:14 08:00:00"), flagged(Flag::Rejected));
    let undated = entry("misc/none.png", None, Meta::default());
    let mut albums = Albums::default();
    albums.add("Trip", [Path::new("2023/paris.jpg")]);
    albums.save_search("Five", "rating>=5");
    Catalog::new(vec![rome, undated, paris(), old], albums)
}

/// Moves one photo; whether that was made.
fn moved(catalog: &mut Catalog, from: &str, to: &str) -> bool {
    let relocated = catalog.relocate(vec![(from.into(), to.into())], &mut Overview::default());
    relocated.refused.is_empty()
}

fn names(catalog: &Catalog, chosen: &[usize]) -> Vec<String> {
    chosen.iter().map(|&at| catalog.entries()[at].name()).collect()
}

fn pick(collection: &Collection) -> Vec<String> {
    let catalog = catalog();
    names(&catalog, &catalog.select(collection, &Query::default(), Sort::default()))
}

/// Twelve days of photos at home in London, then five unplaced ones.
fn home_then_away() -> Catalog {
    let london = Meta { place: Place::try_new(51.5, -0.12, None), ..Meta::default() };
    let mut photos: Vec<Entry> = (1..=12)
        .map(|day| {
            let when = format!("2023:03:{day:02} 12:00:00");
            entry(&format!("home/{day:02}.jpg"), Some(&when), london.clone())
        })
        .collect();
    photos.extend((1..=5).map(|n| {
        entry(&format!("away/{n}.jpg"), Some(&format!("2023:04:20 1{n}:00:00")), Meta::default())
    }));
    Catalog::new(photos, Albums::default())
}

#[test]
fn trips_are_found_again_only_once_a_time_or_place_changes() {
    let mut catalog = home_then_away();
    assert_eq!(catalog.overview().trips, []);
    let away: Vec<usize> = (12..17).collect();
    let lisbon = Place::try_new(38.72, -9.14, None);
    let before = catalog.apply(&away, &Edit::Place(lisbon));
    assert_eq!(catalog.trips().len(), 1);
    drop(catalog.apply(&away, &Edit::Rate(Rating::new(3).expect("rating"))));
    assert_eq!(catalog.overview().trips.len(), 1);
    for (at, meta) in before {
        drop(catalog.replace_meta(at, meta));
    }
    assert_eq!(catalog.trips(), []);
    drop(catalog.apply(&away, &Edit::Place(lisbon)));
    let gone = catalog.remove(&[PathBuf::from("away/1.jpg"), PathBuf::from("away/2.jpg")]);
    assert_eq!(catalog.trips(), [], "three photos are too few");
    catalog.restore(gone);
    assert_eq!(catalog.trips().len(), 1);
}

/// Two shots of a burst, two look-alikes ten minutes apart, two
/// look-alikes months apart, and two copies of one file.
const ALIKE: [(&str, &str); 8] = [
    ("a1.jpg", "2024:01:01 10:00:00"),
    ("a2.jpg", "2024:01:01 10:00:01"),
    ("b1.jpg", "2024:01:01 11:00:00"),
    ("b22.jpg", "2024:01:01 11:10:00"),
    ("c1.jpg", "2024:01:01 12:00:00"),
    ("c22.jpg", "2024:03:01 12:00:00"),
    ("d1.jpg", "2024:01:02 09:00:00"),
    ("d22.jpg", "2024:05:02 09:00:00"),
];

#[test]
fn trips_take_the_names_of_their_places_once_named() {
    let mut catalog = home_then_away();
    let away: Vec<usize> = (12..17).collect();
    drop(catalog.apply(&away, &Edit::Place(Place::try_new(38.72, -9.14, None))));
    assert_eq!(catalog.trips()[0].name, None);
    let gazetteer = Gazetteer::from_text("London\tUK\t51.5\t-0.12\nLisbon\tPT\t38.72\t-9.14\n");
    catalog.name_places(&gazetteer);
    assert_eq!(catalog.trips()[0].name.as_deref(), Some("Lisbon"));
    catalog.name_places(&gazetteer);
    assert_eq!(catalog.overview().trips[0].name.as_deref(), Some("Lisbon"));
}

#[test]
fn moved_photos_keep_their_place_and_albums() {
    let mut catalog = catalog();
    let at = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
    assert!(moved(&mut catalog, "2023/paris.jpg", "trips/paris.jpg"));
    assert_eq!(catalog.find(Path::new("trips/paris.jpg")), Some(at));
    assert_eq!(catalog.find(Path::new("2023/paris.jpg")), None);
    assert!(catalog.albums.contains("Trip", Path::new("trips/paris.jpg")));
    assert!(!moved(&mut catalog, "gone.jpg", "x.jpg"));
    let is_moved = moved(&mut catalog, "2019/old.jpg", "trips/paris.jpg");
    assert!(!is_moved, "a path already in the catalog");
    assert!(catalog.find(Path::new("2019/old.jpg")).is_some());
}

fn paths_of(catalog: &Catalog, path: &str) -> Vec<u16> {
    let same = catalog.entries().iter().filter(|e| e.path() == Path::new(path));
    same.map(|e| e.copy).collect()
}

#[test]
fn virtual_copies_are_numbered_and_found_through_their_photo() {
    let mut catalog = catalog();
    let paris = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
    let first = catalog.add_copy(paris).expect("copy");
    catalog.entries[first].meta.favorite = false;
    let second = catalog.add_copy(first).expect("copy of the copy");
    assert_eq!(names(&catalog, &[first, second]), ["paris.jpg (copy 1)", "paris.jpg (copy 2)"]);
    assert!(!catalog.entries()[second].meta.favorite, "a copy of a copy keeps its edits");
    let path = Path::new("2023/paris.jpg");
    let found = [catalog.find(path), catalog.find_copy(path, 2), catalog.find_copy(path, 3)];
    assert_eq!(found, [Some(paris), Some(second), None]);
    let originals = [catalog.original_of(second), catalog.original_of(paris)];
    assert_eq!(originals, [Some(paris); 2]);
    assert_eq!(catalog.duplicates(), BTreeSet::new(), "a copy is no duplicate");
    assert_eq!(catalog.add_copy(99), None);
    let shown = catalog.select(&Collection::Favorites, &Query::default(), Sort::default());
    assert_eq!(names(&catalog, &shown), ["paris.jpg"]);
}

#[test]
fn virtual_copies_move_with_their_photo_and_go_alone() {
    let mut catalog = catalog();
    let paris = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
    let first = catalog.add_copy(paris).expect("copy");
    catalog.add_copy(first).expect("second copy");
    assert!(moved(&mut catalog, "2023/paris.jpg", "trips/paris.jpg"));
    assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 1, 2]);
    let removed =
        catalog.remove_copies(&[("trips/paris.jpg".into(), 1), ("trips/paris.jpg".into(), 0)]);
    assert_eq!(
        removed.iter().map(|(e, albums)| (e.copy, albums.len())).collect::<Vec<_>>(),
        [(1, 0)]
    );
    assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 2]);
    assert!(catalog.albums.contains("Trip", Path::new("trips/paris.jpg")));
    catalog.restore(removed);
    assert_eq!(paths_of(&catalog, "trips/paris.jpg"), [0, 1, 2], "each after its photo");
    let binned = catalog.remove(&["trips/paris.jpg".into()]);
    assert_eq!((binned.len(), catalog.len()), (3, 3));
}

#[test]
fn binned_photos_leave_and_can_come_back() {
    let mut catalog = catalog();
    let removed = catalog.remove(&["2023/paris.jpg".into(), "misc/none.png".into()]);
    assert_eq!(removed.len(), 2);
    assert_eq!(catalog.len(), 2);
    assert_eq!(catalog.albums.count("Trip"), 0);
    let rome = catalog.find(Path::new("2023/sub/rome.jpg")).expect("rome");
    assert_eq!(catalog.entries()[rome].name(), "rome.jpg");
    catalog.restore(removed);
    assert_eq!(catalog.len(), 4);
    assert!(catalog.albums.contains("Trip", Path::new("2023/paris.jpg")));
    let back = catalog.find(Path::new("2023/paris.jpg")).expect("paris");
    assert!(catalog.entries()[back].meta.favorite);
}

#[test]
fn the_timeline_is_ordered_by_capture_time() {
    let catalog = catalog();
    assert_eq!(names(&catalog, &[0, 1, 2, 3]), ["none.png", "old.jpg", "paris.jpg", "rome.jpg"]);
    assert_eq!(pick(&Collection::All), ["rome.jpg", "paris.jpg", "old.jpg", "none.png"]);
    assert_eq!(catalog.find(Path::new("2019/old.jpg")), Some(1));
    assert_eq!(catalog.len(), 4);
}

#[expect(clippy::too_many_lines, reason = "one row per collection reads best as a table")]
fn cases() -> Vec<(Collection, &'static str)> {
    let tag = Tag::parse("Places").expect("tag");
    let area = Bounds { south: 40.0, west: 0.0, north: 50.0, east: 5.0 };
    vec![
        (Collection::Favorites, "paris"),
        (Collection::Picked, "rome"),
        (Collection::Rejected, "old"),
        (Collection::Year(2023), "rome paris"),
        (Collection::Month(2023, 5), "paris"),
        (Collection::Undated, "none"),
        (Collection::Folder("2023".into()), "rome paris"),
        (Collection::Album("Trip".into()), "paris"),
        (Collection::Search("Five".into()), "paris"),
        (Collection::Tag(tag), "paris"),
        (Collection::Untagged, "rome old none"),
        (Collection::Person("ada".into()), "paris"),
        (Collection::Camera("pixel".into()), "paris"),
        (Collection::Country("France".into()), "paris"),
        (Collection::Town("Paris".into(), "France".into()), "paris"),
        (Collection::Unplaced, "rome old none"),
        (Collection::Area(area), "paris"),
        (Collection::OnThisDay(5, 14), "paris old"),
        (Collection::Paths(vec!["2019/old.jpg".into()]), "old"),
    ]
}

#[test]
fn every_collection_picks_its_own_photos() {
    for (collection, wanted) in cases() {
        let stems: Vec<String> = pick(&collection)
            .iter()
            .map(|n| n.split('.').next().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(stems.join(" "), wanted, "{collection:?}");
    }
}

#[test]
fn bounds_can_cross_the_date_line() {
    let pacific = Bounds { south: -10.0, west: 170.0, north: 10.0, east: -170.0 };
    assert!(pacific.contains(0.0, 179.0) && pacific.contains(0.0, -175.0));
    assert!(!pacific.contains(0.0, 0.0) && !pacific.contains(20.0, 179.0));
}

#[test]
fn sorting_follows_the_chosen_key() {
    let catalog = catalog();
    let by = |key, descending| {
        names(
            &catalog,
            &catalog.select(&Collection::All, &Query::default(), Sort { key, descending }),
        )
    };
    assert_eq!(by(SortKey::Name, false), ["none.png", "old.jpg", "paris.jpg", "rome.jpg"]);
    assert_eq!(by(SortKey::Rating, true)[0], "paris.jpg");
    assert_eq!(by(SortKey::Size, false)[0], "old.jpg");
    assert_eq!(by(SortKey::Folder, false), ["old.jpg", "paris.jpg", "rome.jpg", "none.png"]);
    let searched = catalog.select(&Collection::All, &Query::parse("is:pick"), Sort::default());
    assert_eq!(names(&catalog, &searched), ["rome.jpg"]);
}

#[test]
fn shifting_dates_moves_each_photo_from_its_own_time() {
    let mut catalog = catalog();
    let dated: Vec<usize> = (0..catalog.entries().len())
        .filter(|&at| catalog.entries()[at].local().is_some())
        .collect();
    let before: Vec<i64> = dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
    let all: Vec<usize> = (0..catalog.entries().len()).collect();
    let changed = catalog.shift_dates(&all, 3_600);
    assert_eq!(changed.len(), dated.len());
    let after: Vec<i64> = dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
    assert!(before.iter().zip(&after).all(|(b, a)| a - b == 3_600));
    drop(catalog.apply(&all, &Edit::Taken(None)));
    let back: Vec<i64> = dated.iter().filter_map(|&at| catalog.entries()[at].moment()).collect();
    assert_eq!(back, before);
}

#[test]
fn edits_report_only_real_changes() {
    let mut catalog = catalog();
    let changed = catalog.apply(&[0, 2, 99], &Edit::Favorite(true));
    assert_eq!(changed.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0]);
    assert!(!changed[0].1.favorite);
    let before = catalog.replace_meta(0, Meta::default());
    assert!(before.is_some_and(|m| m.favorite) && !catalog.entries()[0].meta.favorite);
    assert!(catalog.replace_meta(99, Meta::default()).is_none());
}

fn pick_from(catalog: &Catalog, collection: &Collection) -> Vec<String> {
    names(catalog, &catalog.select(collection, &Query::default(), Sort::default()))
}

#[test]
fn the_overview_counts_every_section() {
    let overview = catalog().overview();
    assert_eq!(
        (overview.total, overview.favorites, overview.picked, overview.rejected),
        (4, 1, 1, 1)
    );
    assert_eq!((overview.undated, overview.untagged, overview.unplaced), (1, 3, 3));
    assert_eq!(overview.years[0], Year { year: 2023, count: 2, months: vec![(5, 1), (6, 1)] });
    assert_eq!(overview.years[1].year, 2019);
}

#[test]
fn the_overview_groups_folders_tags_and_labels() {
    let overview = catalog().overview();
    assert!(overview.folders.contains(&(PathBuf::from("2023"), 2)));
    assert!(overview.folders.contains(&(PathBuf::from("2023/sub"), 1)));
    let tags: Vec<_> = overview.tags.iter().map(|(t, c)| (t.as_str(), *c)).collect();
    assert_eq!(tags, [("Places", 1), ("Places/France", 1)]);
    assert_eq!(overview.people, [("Ada".to_owned(), 1)]);
    assert_eq!(overview.cameras, [("Pixel".to_owned(), 1)]);
    assert_eq!(overview.countries[0].towns, [("Paris".to_owned(), 1)]);
    assert_eq!(overview.albums, [("Trip".to_owned(), 1)]);
    assert_eq!(overview.searches[0].0, "Five");
}

#[test]
fn things_seen_make_a_collection_and_a_count() {
    let mut catalog = catalog();
    let rome = catalog.find(Path::new("2023/sub/rome.jpg")).expect("rome");
    let rome_content = catalog.entries()[rome].facts.content;
    catalog.see(|content| {
        if content == rome_content { vec!["church".into(), "Bell cote".into()] } else { vec![] }
    });
    assert_eq!(pick_from(&catalog, &Collection::Thing("church".into())), ["rome.jpg"]);
    let overview = catalog.overview();
    assert_eq!(overview.things, [("Bell cote".to_owned(), 1), ("church".to_owned(), 1)]);
    let found = catalog.select(&Collection::All, &Query::parse("church"), Sort::default());
    assert_eq!(names(&catalog, &found), ["rome.jpg"]);
}

#[test]
fn a_run_of_photos_makes_an_event_to_browse() {
    let times = ["10:00", "10:05", "11:00", "12:30", "13:00"];
    let mut entries: Vec<Entry> = times
        .iter()
        .enumerate()
        .map(|(n, at)| {
            let when = format!("2024:06:01 {at}:00");
            entry(&format!("party/{n}.jpg"), Some(&when), Meta::default())
        })
        .collect();
    entries.push(entry("later.jpg", Some("2024:06:02 10:00:00"), Meta::default()));
    let catalog = Catalog::new(entries, Albums::default());
    let events = catalog.overview().events;
    assert_eq!(events.len(), 1);
    let party = Collection::Event(events[0].first, events[0].last);
    assert_eq!(pick_from(&catalog, &party), ["4.jpg", "3.jpg", "2.jpg", "1.jpg", "0.jpg"]);
}

#[test]
fn a_new_photo_joins_at_the_end_once() {
    let mut catalog = catalog();
    let before = catalog.len();
    let made = entry("Collages/Collage.jpg", Some("2001:01:01 00:00:00"), Meta::default());
    assert_eq!(catalog.add(made.clone()), Some(before));
    assert_eq!(catalog.add(made), None);
    assert_eq!(catalog.find(Path::new("Collages/Collage.jpg")), Some(before));
    let found = catalog.select(&Collection::All, &Query::parse("collage"), Sort::default());
    assert_eq!(found, [before]);
}

#[test]
fn places_are_named_from_a_gazetteer() {
    let mut catalog = catalog();
    let towns = vec![crate::places::Town {
        name: "Lutetia".into(),
        country: "Gaul".into(),
        latitude: 48.85,
        longitude: 2.35,
    }];
    catalog.name_places(&Gazetteer::new(towns));
    let named: Vec<_> = catalog.entries().iter().filter_map(|e| e.place_name.clone()).collect();
    assert_eq!(named, [PlaceName { city: "Lutetia".into(), country: "Gaul".into() }]);
}

mod alike;
mod changes;
mod found;
mod renaming;
mod roughly;
mod staying;
mod trashed;
