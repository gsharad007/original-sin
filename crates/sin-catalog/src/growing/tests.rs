use sin_core::MediaKind;

use super::*;
use crate::meta::{Face, Flag};
use crate::quality::Quality;
use crate::testing::taken_at;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
/// 2015-05-04 09:00 by the camera's clock.
const MAY: i64 = 1_430_730_000;

/// A photo taken `at` with `name`'s face of `width` across, if any.
fn photo(at: i64, name: &str, width: f64) -> Entry {
    let mut entry = taken_at(at);
    let area = Area::from_fractions(0.5, 0.5, width, width);
    entry.meta.people.push(Face { name: name.into(), area });
    entry.quality = Some(Quality { sharpness: 40, faces: 1, eyes_closed: 0 });
    entry
}

fn ats(grown: &[Grown]) -> Vec<usize> {
    grown.iter().map(|grown| grown.at).collect()
}

#[test]
fn one_photo_a_day_oldest_first_with_the_largest_open_eyed_face() {
    let mut blinking = photo(MAY + HOUR, "Ana", 0.5);
    blinking.quality = Some(Quality { sharpness: 90, faces: 1, eyes_closed: 1 });
    let entries = vec![
        photo(MAY + 400 * DAY, "Ana", 0.2),
        photo(MAY, "Ana", 0.1),
        blinking,
        photo(MAY + 2 * HOUR, "Ana", 0.3),
        photo(MAY + 3 * HOUR, "Ana", 0.2),
        photo(MAY + 30 * DAY, "Bo", 0.3),
    ];
    let grown = photos(&entries, "Ana");
    assert_eq!(ats(&grown), [3, 0], "the largest open-eyed face of the day, then a year on");
    assert_eq!(grown[0].face, Area::from_fractions(0.5, 0.5, 0.3, 0.3).expect("area"));
    assert_eq!([grown[0].when(), grown[1].when()], ["May 2015", "June 2016"]);
}

#[test]
fn copies_videos_rejected_undated_unmarked_and_tiny_faces_are_left_out() {
    let mut copy = photo(MAY, "Ana", 0.3);
    copy.copy = 1;
    let mut video = photo(MAY + DAY, "Ana", 0.3);
    video.facts.kind = MediaKind::Video;
    let mut rejected = photo(MAY + 2 * DAY, "Ana", 0.3);
    rejected.meta.flag = Flag::Rejected;
    let mut undated = photo(MAY + 3 * DAY, "Ana", 0.3);
    undated.facts.local = None;
    let mut unmarked = photo(MAY + 4 * DAY, "Ana", 0.3);
    unmarked.meta.people[0].area = None;
    let tiny = photo(MAY + 5 * DAY, "Ana", 0.03);
    let kept = photo(MAY + 6 * DAY, "Ana", 0.05);
    let entries = vec![copy, video, rejected, undated, unmarked, tiny, kept];
    assert_eq!(ats(&photos(&entries, "Ana")), [6]);
    assert_eq!(photos(&entries, "Bo"), Vec::<Grown>::new());
}

#[test]
fn old_prints_dated_to_the_year_are_all_kept_where_it_starts() {
    let print = |said| {
        let mut print = photo(MAY, "Ana", 0.3);
        print.meta.taken = crate::when::said(said);
        print
    };
    let entries = vec![photo(MAY, "Ana", 0.3), print("1987"), print("1987"), print("1980s")];
    let grown = photos(&entries, "Ana");
    assert_eq!(ats(&grown), [1, 2, 0], "but not those of a whole decade");
    assert_eq!(grown[0].when(), "1987");
}

#[test]
fn past_the_most_days_are_taken_evenly_from_first_to_last() {
    let entries: Vec<Entry> = (0..1_000).map(|n| photo(MAY + n * DAY, "Ana", 0.2)).collect();
    let grown = photos(&entries, "Ana");
    assert_eq!(grown.len(), MOST);
    assert_eq!((grown[0].at, grown[MOST - 1].at), (0, 999), "the first and last day stay");
    let gaps: Vec<usize> = grown.windows(2).map(|pair| pair[1].at - pair[0].at).collect();
    assert!(gaps.iter().all(|&gap| (1..=2).contains(&gap)), "{gaps:?}");
    let few: Vec<Grown> = (0..3).map(|at| Grown { at, ..grown[0] }).collect();
    assert_eq!(ats(&evenly(few.clone(), 1)), [0]);
    assert_eq!(ats(&evenly(few, 2)), [0, 2]);
}
