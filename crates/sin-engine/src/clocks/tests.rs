use std::path::PathBuf;

use jiff::tz::Offset;
use proptest::prelude::*;
use sin_core::{ContentHash, MediaKind, UtcSecond};

use super::*;

const NOON: i64 = 1_700_000_000;

fn zone(hours: i8) -> TimeZone {
    TimeZone::fixed(Offset::constant(hours))
}

/// A photo taken at `utc` on a clock `hours` ahead, by `camera`.
fn photo(utc: i64, hours: i64, camera: &str) -> Facts {
    Facts {
        local: Some(LocalSecond::from_unix(utc + hours * 3600)),
        utc: Some(UtcSecond::from_unix(utc)),
        camera: Camera::parse(camera),
        ..Facts::bare(PathBuf::from("a.jpg"), MediaKind::Photo, ContentHash::from_bytes([1; 32]))
    }
}

/// A video that gives only the universal time it was made.
fn video(utc: i64, camera: &str) -> Facts {
    Facts {
        utc: Some(UtcSecond::from_unix(utc)),
        camera: Camera::parse(camera),
        ..Facts::bare(PathBuf::from("b.mp4"), MediaKind::Video, ContentHash::from_bytes([2; 32]))
    }
}

/// The clock offset, in hours, a settled video was put on.
fn hours_of(fact: &Facts) -> Option<i64> {
    Some((fact.local?.unix() - fact.utc?.unix()) / 3600)
}

fn settled(mut facts: Vec<Facts>, here: i8) -> Vec<Facts> {
    settle(&mut facts, &zone(here));
    facts
}

#[test]
fn a_clock_shows_the_time_of_its_zone() {
    let utc = UtcSecond::from_unix(NOON);
    let shown = |hours| clock_in(utc, &zone(hours)).map(LocalSecond::unix);
    assert_eq!((shown(5), shown(-3)), (Some(NOON + 5 * 3600), Some(NOON - 3 * 3600)));
    assert_eq!(clock_here(utc), clock_in(utc, &TimeZone::system()));
    assert!(clock_here(utc).is_some());
}

#[test]
fn a_video_is_put_on_the_clock_of_the_photo_taken_nearest() {
    let facts = vec![
        photo(NOON - 3600, 9, "Pixel 8"),
        video(NOON, "Pixel 8"),
        photo(NOON + 7 * 3600, 1, "Pixel 8"),
    ];
    let facts = settled(facts, -5);
    assert_eq!(hours_of(&facts[1]), Some(9), "Tokyo's clock, not this computer's");
    assert!(facts[1].clock_guessed);
    assert!(!facts[0].clock_guessed && !facts[2].clock_guessed, "photos are left as they were");
}

#[test]
fn a_photo_from_the_same_camera_counts_before_a_nearer_one() {
    let facts = vec![
        photo(NOON - 60, 2, "Someone else's phone"),
        photo(NOON - 4 * 3600, 9, "Pixel 8"),
        video(NOON, "Pixel 8"),
    ];
    assert_eq!(hours_of(&settled(facts, 0)[2]), Some(9));
    let unknown = vec![photo(NOON - 60, 2, "Someone else's phone"), video(NOON, "")];
    assert_eq!(hours_of(&settled(unknown, 0)[1]), Some(2), "a video naming no camera");
}

#[test]
fn with_no_photo_within_half_a_day_this_computers_clock_is_used() {
    let facts = vec![photo(NOON - NEAR - 1, 9, "Pixel 8"), video(NOON, "Pixel 8")];
    assert_eq!(hours_of(&settled(facts, -5)[1]), Some(-5));
    let at_the_edge = vec![photo(NOON - NEAR, 9, "Pixel 8"), video(NOON, "Pixel 8")];
    assert_eq!(hours_of(&settled(at_the_edge, -5)[1]), Some(9));
    assert_eq!(hours_of(&settled(vec![video(NOON, "Pixel 8")], 3)[0]), Some(3));
}

#[test]
fn guessed_clocks_and_impossible_offsets_are_not_followed() {
    let guessed = Facts { clock_guessed: true, ..photo(NOON - 60, 9, "Pixel 8") };
    let wild = photo(NOON - 120, 20, "Pixel 8");
    let facts = settled(vec![guessed, wild, video(NOON, "Pixel 8")], 1);
    assert_eq!(hours_of(&facts[2]), Some(1));
}

#[test]
fn offsets_are_rounded_to_the_quarter_hour() {
    let mut nepal = photo(NOON - 60, 0, "Pixel 8");
    nepal.local = Some(LocalSecond::from_unix(NOON - 60 + 5 * 3600 + 45 * 60 + 7));
    let facts = settled(vec![nepal, video(NOON, "Pixel 8")], 0);
    let offset = facts[1].local.map(LocalSecond::unix).zip(facts[1].utc.map(UtcSecond::unix));
    assert_eq!(offset.map(|(local, utc)| local - utc), Some(5 * 3600 + 45 * 60));
}

#[test]
fn a_video_that_says_its_own_clock_is_left_alone_and_a_guess_is_guessed_again() {
    let mut iphone = video(NOON, "iPhone 14 Pro");
    iphone.local = Some(LocalSecond::from_unix(NOON - 7 * 3600));
    let guessed = Facts {
        local: Some(LocalSecond::from_unix(NOON)),
        clock_guessed: true,
        ..video(NOON + 60, "Pixel 8")
    };
    let facts = settled(vec![iphone, guessed, photo(NOON + 120, 2, "Pixel 8")], 0);
    assert_eq!((hours_of(&facts[0]), facts[0].clock_guessed), (Some(-7), false));
    assert_eq!((hours_of(&facts[1]), facts[1].clock_guessed), (Some(2), true));
    let unknown = settled(vec![Facts { utc: None, ..video(NOON, "Pixel 8") }], 0);
    assert_eq!(unknown[0].local, None, "no time at all");
}

proptest! {
    /// Whatever the files, a settled video's clock is within the widest
    /// offset of its universal time, and settling twice changes nothing.
    #[test]
    fn settling_is_bounded_and_settles(
        files in prop::collection::vec((any::<bool>(), -200_000i64..200_000, -14i64..=14, 0u8..3), 0..40),
        here in -12i8..=14,
    ) {
        let facts: Vec<Facts> = files
            .iter()
            .map(|&(is_photo, at, hours, camera)| {
                let camera = ["Pixel 8", "Galaxy S24", ""][usize::from(camera)];
                if is_photo { photo(NOON + at, hours, camera) } else { video(NOON + at, camera) }
            })
            .collect();
        let once = settled(facts, here);
        for fact in once.iter().filter(|fact| fact.kind == MediaKind::Video) {
            let offset = fact.local.expect("settled").unix() - fact.utc.expect("given").unix();
            prop_assert!(offset.abs() <= WIDEST && offset % QUARTER == 0);
        }
        let clocks = |facts: &[Facts]| -> Vec<_> {
            facts.iter().map(|fact| (fact.local, fact.clock_guessed)).collect()
        };
        let first = clocks(&once);
        prop_assert_eq!(first, clocks(&settled(once, here)));
    }
}

proptest! {
    /// Halving finds a file as near as looking at every one does.
    #[test]
    fn halving_finds_the_nearest_as_looking_at_all_does(
        mut known in prop::collection::vec((-100_000i64..100_000, -56i64..=56), 0..60),
        utc in -150_000i64..150_000,
    ) {
        known.sort_unstable();
        let closest = known.iter().map(|&(when, _)| (when - utc).abs()).filter(|&d| d <= NEAR).min();
        match (nearest(&known, utc), closest) {
            (None, None) => {}
            (Some(offset), Some(distance)) => prop_assert!(
                known.iter().any(|&(when, o)| o == offset && (when - utc).abs() == distance)
            ),
            (found, wanted) => prop_assert!(false, "{found:?} for {wanted:?}"),
        }
    }
}
