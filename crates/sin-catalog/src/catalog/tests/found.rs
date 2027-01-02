use super::*;
use crate::catalog::found::found_once;

const TOWNS: &str = "Paris\tFrance\t48.85\t2.35\nLisbon\tPortugal\t38.72\t-9.14\n";

/// Where in memory each thing found among the photos is kept: finding it
/// again moves it.
fn kept(catalog: &Catalog) -> [usize; 4] {
    let _ = (catalog.overview(), catalog.copies(), catalog.stacks());
    let found = &catalog.found;
    [
        found.copies.get().map_or(0, |found| found.groups.as_ptr().addr()),
        catalog.bursts().as_ptr().addr(),
        catalog.events().as_ptr().addr(),
        std::ptr::from_ref(catalog.stacks()).addr(),
    ]
}

/// Two shots of a burst, twice the same file, and enough for an event.
fn day_out() -> Catalog {
    let mut photos: Vec<Entry> = (0..6)
        .map(|n| {
            entry(
                &format!("day/{n}.jpg"),
                Some(&format!("2024:05:01 10:00:0{n}")),
                Meta::clone(&paris().meta),
            )
        })
        .collect();
    for photo in &mut photos {
        photo.facts.camera = Camera::parse("Pixel");
    }
    Catalog::new(photos, Albums::default())
}

/// A core that waits for the others takes up other work, which may ask for
/// what it is looking for itself.
#[test]
fn what_is_looked_for_can_be_asked_for_meanwhile() {
    let (done, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let cell = std::sync::OnceLock::new();
        let found = *found_once(&cell, || 1 + found_once(&cell, || 1));
        done.send(found).expect("still waited for");
    });
    let found = told.recv_timeout(std::time::Duration::from_secs(20));
    assert_eq!(found, Ok(1), "it waits for itself");
}

#[test]
fn a_star_or_a_tag_makes_nothing_be_found_again() {
    let mut catalog = day_out();
    let before = kept(&catalog);
    assert!(!catalog.bursts().is_empty() && !catalog.events().is_empty());
    for edit in [Edit::Rate(Rating::default()), Edit::Favorite(false)] {
        assert_eq!(catalog.apply(&[0], &edit).len(), 1);
        assert_eq!(kept(&catalog), before);
    }
    assert_eq!(catalog.overview().favorites, 5, "the counts are new all the same");
}

#[test]
fn what_is_found_follows_photos_that_come_go_or_change_their_time() {
    let mut catalog = day_out();
    assert_eq!(catalog.overview().in_bursts, 6);
    drop(catalog.apply(&[5], &Edit::Taken(crate::when::said("2024-05-01 12:00"))));
    assert_eq!(catalog.overview().in_bursts, 5);
    catalog.add_copy(0).expect("a copy");
    assert_eq!(catalog.overview().events[0].count, 7);
    drop(catalog.remove(&["day/0.jpg".into()]));
    assert_eq!((catalog.overview().in_bursts, catalog.overview().events[0].count), (4, 5));
}

#[test]
fn a_raw_file_moved_away_from_its_photo_is_no_longer_kept_with_it() {
    let when = Some("2024:05:01 10:00:00");
    let pair = ["day/a.jpg", "day/a.dng"].map(|name| entry(name, when, Meta::default()));
    let mut catalog = Catalog::new(pair.into(), Albums::default());
    assert_eq!(catalog.stacks().len(), 1);
    assert!(moved(&mut catalog, "day/a.dng", "raw/a.dng"));
    assert!(catalog.stacks().is_empty());
}

#[test]
fn only_the_photos_asked_about_are_named() {
    let mut catalog = day_out();
    let named = |catalog: &Catalog| {
        let names = catalog.entries().iter().map(|e| e.place_name.as_ref().map(|n| n.city.clone()));
        names.collect::<Vec<_>>()
    };
    catalog.name_places_of([1, 99], &Gazetteer::from_text(TOWNS));
    assert_eq!(named(&catalog)[..2], [None, Some("Paris".to_owned())]);
    drop(catalog.apply(&[1], &Edit::Place(Place::try_new(38.72, -9.14, None))));
    catalog.name_places_of([1], &Gazetteer::from_text(TOWNS));
    assert_eq!(named(&catalog)[1].as_deref(), Some("Lisbon"));
    assert_eq!(catalog.overview().countries.len(), 1);
}

#[test]
fn counts_brought_up_to_date_are_those_made_anew() {
    let mut catalog = catalog();
    let mut overview = catalog.overview();
    let tag = |name| Tag::parse(name).expect("tag");
    let edits = [
        Edit::Favorite(true),
        Edit::Flag(Flag::Picked),
        Edit::Flag(Flag::Rejected),
        Edit::AddTag(tag("sea/shells")),
        Edit::RemoveTag(tag("sea/shells")),
        Edit::Place(Place::try_new(38.72, -9.14, None)),
        Edit::Taken(LocalSecond::parse_exif("1999:01:01 10:00:00").map(When::At)),
        Edit::AddPerson(Face { name: "Ann".into(), area: None }),
        Edit::Rate(Rating::new(3).expect("stars")),
    ];
    for edit in edits {
        let before = overview.clone();
        let changed = catalog.apply(&[0, 2], &edit);
        catalog.albums.add(&format!("{edit:?}"), [catalog.entries[0].path()]);
        catalog.recount(&mut overview, &changed);
        assert_eq!(overview, catalog.overview(), "{edit:?}");
        assert_ne!(overview, before, "{edit:?}");
    }
}

#[test]
fn copies_are_ranked_again_only_when_asked() {
    let mut catalog = day_out();
    let best = |catalog: &Catalog| catalog.copies().best().into_iter().collect::<Vec<_>>();
    let before = best(&catalog);
    assert_ne!(before, [3]);
    drop(catalog.apply(&[0, 1, 2, 4, 5], &Edit::Rate(Rating::default())));
    assert_eq!(best(&catalog), before, "nothing moves under the eyes");
    catalog.rank_copies();
    assert_eq!(best(&catalog), [3]);
}

#[test]
fn a_star_leaves_the_counts_that_cannot_have_changed() {
    let mut catalog = day_out();
    let mut overview = catalog.overview();
    overview.in_bursts = 99;
    let before = catalog.apply(&[0], &Edit::Favorite(false));
    catalog.recount(&mut overview, &before);
    assert_eq!((overview.favorites, overview.in_bursts), (5, 99));
    let before = catalog.apply(&[0], &Edit::Place(None));
    catalog.recount(&mut overview, &before);
    assert_eq!((overview.favorites, overview.in_bursts), (5, 6));
}

#[test]
fn what_a_photo_taken_out_had_no_part_in_is_not_looked_for_again() {
    let mut catalog = day_out();
    catalog.entries.push(entry("alone.jpg", None, Meta::default()));
    let bursts = catalog.bursts().to_vec();
    let copies = catalog.copies().groups.clone();
    assert!(!bursts.is_empty() && !copies.is_empty() && catalog.stacks().is_empty());
    drop(catalog.remove(&["alone.jpg".into()]));
    let found = &catalog.found;
    assert_eq!(found.bursts.get(), Some(&bursts));
    assert_eq!(found.copies.get().map(|found| &found.groups), Some(&copies));
    assert_eq!(found.taken.get().map(Vec::len), Some(6));
}

#[test]
fn words_written_in_a_photo_are_kept_with_it() {
    let mut catalog = day_out();
    catalog.read(|_| vec!["menu".into()]);
    assert!(catalog.entries().iter().all(|entry| entry.writing == ["menu"]));
}
