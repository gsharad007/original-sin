use std::collections::BTreeSet;

use std::path::PathBuf;

use sin_core::{ContentHash, Facts, MediaKind};

use super::*;
use crate::meta::{Meta, Rating};
use crate::quality::Quality;
use crate::testing::taken_at;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
/// 2024-07-01 09:00 by the camera's clock.
const JULY: i64 = 1_719_824_400;

fn photo(at: i64) -> Entry {
    let mut entry = taken_at(at);
    entry.quality = Some(Quality { sharpness: 40, faces: 0, eyes_closed: 0 });
    entry
}

/// `count` photos an hour apart for each of `days` days, ten hours a day.
fn holiday(days: i64) -> Vec<Entry> {
    (0..days)
        .flat_map(|day| (0..10).map(move |hour| photo(JULY + day * DAY + hour * HOUR)))
        .collect()
}

fn all(entries: &[Entry]) -> Vec<usize> {
    (0..entries.len()).collect()
}

#[test]
fn a_set_gives_three_times_its_square_root_within_bounds() {
    let counts = [0, 5, 20, 100, 10_000, 1_000_000].map(how_many);
    assert_eq!(counts, [0, 5, 14, 30, 300, 500]);
}

#[test]
fn highlights_are_spread_over_every_day_in_the_order_given() {
    let entries = holiday(10);
    let mut chosen = all(&entries);
    chosen.reverse();
    let picked = pick(&entries, &chosen, &[]);
    assert_eq!(picked.len(), how_many(100));
    assert!(picked.windows(2).all(|pair| pair[0] > pair[1]), "kept in the order given");
    let days: BTreeSet<usize> = picked.iter().map(|&at| at / 10).collect();
    assert_eq!(days.len(), 10, "every day has some");
}

#[test]
fn loved_photos_always_come_and_the_best_of_each_stretch_fills_up() {
    let mut entries = holiday(10);
    entries[3].meta.favorite = true;
    entries[4].meta.flag = Flag::Picked;
    entries[5].meta.rating = Rating::new(4).expect("rating");
    entries[60].meta.rating = Rating::new(2).expect("rating");
    let picked = pick(&entries, &all(&entries), &[]);
    for loved in [3, 4, 5, 60] {
        assert!(picked.contains(&loved), "{loved} in {picked:?}");
    }
    assert!(
        !picked.contains(&0) || !picked.contains(&1),
        "the stretch with a loved photo adds none"
    );
}

#[test]
fn rejected_blurry_shut_eyed_screenshots_and_documents_are_left_out() {
    let mut entries: Vec<Entry> = (0..12).map(|n| photo(JULY + n * DAY)).collect();
    entries[0].meta.flag = Flag::Rejected;
    entries[1].quality = Some(Quality { sharpness: 5, faces: 0, eyes_closed: 0 });
    entries[2].quality = Some(Quality { sharpness: 40, faces: 2, eyes_closed: 1 });
    entries[2].meta.people = vec![crate::meta::Face { name: "Ada".into(), area: None }];
    entries[3].things = vec!["screenshot".into()];
    entries[4].things = vec!["document".into()];
    entries[5].quality = Some(Quality { sharpness: 5, faces: 0, eyes_closed: 0 });
    entries[5].meta.favorite = true;
    let picked = pick(&entries, &all(&entries), &[]);
    assert_eq!(picked, [5, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn one_of_each_burst_comes_the_sharpest_with_open_eyes() {
    let mut entries: Vec<Entry> = (0..5).map(|n| photo(JULY + n)).collect();
    entries[1].quality = Some(Quality { sharpness: 90, faces: 1, eyes_closed: 1 });
    entries[3].quality = Some(Quality { sharpness: 70, faces: 1, eyes_closed: 0 });
    let picked = pick(&entries, &all(&entries), &[vec![0, 1, 2, 3, 4]]);
    assert_eq!(picked, [3]);
}

#[test]
fn of_two_as_good_the_one_with_open_eyes_comes() {
    let mut entries = [0, 1].map(|at| photo(JULY + at));
    entries[0].meta.rating = Rating::new(2).expect("rating");
    entries[0].quality = Some(Quality { sharpness: 90, faces: 1, eyes_closed: 1 });
    assert_eq!(score(&entries[0]), score(&entries[1]));
    assert_eq!(pick(&entries, &[0, 1], &[vec![0, 1]]), [1]);
}

#[test]
fn people_edits_and_captions_make_a_photo_better() {
    let mut entry = photo(JULY);
    let plain = score(&entry);
    entry.meta.caption = Some("the bay".into());
    entry.things = vec!["people".into()];
    entry.meta.develop.exposure = 10;
    assert_eq!(score(&entry), plain + 4);
}

#[test]
fn undated_photos_come_last_in_time_but_still_count() {
    let mut entries = vec![photo(JULY), photo(JULY + DAY)];
    entries.push(Entry::new(
        Facts::bare(PathBuf::from("b.jpg"), MediaKind::Photo, ContentHash::from_bytes([1; 32])),
        Meta::default(),
    ));
    assert_eq!(pick(&entries, &all(&entries), &[]), [0, 1, 2]);
    assert_eq!(pick(&entries, &[], &[]), Vec::<usize>::new());
}
