//! Properties of the judge and the plan over random files.

use std::collections::BTreeSet;
use std::path::PathBuf;

use proptest::prelude::*;
use sin_core::{
    Action, Alike, Camera, ContentHash, Decisions, Dimensions, Doubt, Facts, Layout, LocalSecond,
    MediaKind, Place, Plan, SkipReason, UtcSecond, Verdict, VisualHash, is_sidecar_for, judge,
};

fn arb_facts(prefix: &'static str) -> impl Strategy<Value = Facts> {
    (
        0u8..4,
        prop::option::of(0i64..3),
        prop::option::of(0u8..2),
        any::<bool>(),
        0u8..6,
        (1u32..3, prop::option::of(0u32..3)),
    )
        .prop_map(move |(label, second, camera, wide, name, (scale, look))| Facts {
            bytes: 10,
            local: second
                .and_then(|s| LocalSecond::parse_exif(&format!("2024:03:15 10:20:{:02}", s * 7))),
            utc: second.map(|s| UtcSecond::from_unix(1_700_000_000 + s)),
            shape: if wide {
                Dimensions::try_new(2000 * scale, 1500 * scale)
            } else {
                Dimensions::try_new(1500 * scale, 1500 * scale)
            },
            visual: look.map(|look| VisualHash::from_bits((1 << (look * 5)) - 1)),
            camera: camera.and_then(|c| Camera::parse(&format!("cam{c}"))),
            ..Facts::bare(
                PathBuf::from(format!("{prefix}/{}/IMG_{name}.jpg", label % 2)),
                MediaKind::Photo,
                ContentHash::from_bytes([label; 32]),
            )
        })
}

fn unique_paths(files: Vec<Facts>) -> Vec<Facts> {
    let mut seen = BTreeSet::new();
    files.into_iter().filter(|facts| seen.insert(facts.path.clone())).collect()
}

fn scene() -> impl Strategy<Value = (Vec<Facts>, Vec<Facts>)> {
    (
        prop::collection::vec(arb_facts("lib"), 0..6).prop_map(unique_paths),
        prop::collection::vec(arb_facts("Photos from 2024"), 0..8).prop_map(unique_paths),
    )
}

fn copies(actions: &[Action]) -> Vec<(&PathBuf, &PathBuf)> {
    actions
        .iter()
        .filter_map(|a| if let Action::Copy(job) = a { Some((&job.from, &job.to)) } else { None })
        .collect()
}

proptest! {
    #[test]
    fn every_takeout_file_gets_exactly_one_verdict((library, takeout) in scene()) {
        let paths: Vec<_> = judge(&library, &takeout).into_iter().map(|j| j.takeout).collect();
        let expected: Vec<_> = takeout.iter().map(|f| f.path.clone()).collect();
        prop_assert_eq!(paths, expected);
    }

    #[test]
    fn exact_copies_are_never_imported((library, takeout) in scene()) {
        let held: BTreeSet<_> = library.iter().map(|f| f.content).collect();
        for (facts, judgement) in takeout.iter().zip(judge(&library, &takeout)) {
            prop_assert!(!(held.contains(&facts.content) && judgement.verdict == Verdict::Import));
        }
    }

    #[test]
    fn the_same_shot_looks_the_same_and_is_no_richer((library, takeout) in scene()) {
        for (facts, judgement) in takeout.iter().zip(judge(&library, &takeout)) {
            if let Verdict::Review { doubt: Doubt::Same, candidates } = &judgement.verdict {
                let owner = library.iter().find(|f| f.path == candidates[0]).expect("in the library");
                prop_assert!(facts.looks_like(owner) && !facts.richer_than(owner));
            }
        }
    }

    #[test]
    fn only_the_same_bytes_are_skipped_unasked((library, takeout) in scene()) {
        let plan = Plan::new(&library, &takeout, judge(&library, &takeout), Layout::YearDay);
        let held: BTreeSet<_> = library.iter().map(|f| f.content).collect();
        for (facts, action) in takeout.iter().zip(plan.actions(&Decisions::new())) {
            if let Action::Skip { why: SkipReason::Covered { .. }, .. } = action {
                prop_assert!(held.contains(&facts.content));
            }
        }
    }

    #[test]
    fn destinations_never_clash_with_the_library_or_each_other((library, takeout) in scene()) {
        let plan = Plan::new(&library, &takeout, judge(&library, &takeout), Layout::YearDay);
        let actions = plan.actions(&Decisions::new());
        let keys: Vec<_> = copies(&actions).iter().map(|(_, to)| to.to_string_lossy().to_lowercase()).collect();
        let library_keys: BTreeSet<_> = library.iter().map(|f| f.path.to_string_lossy().to_lowercase()).collect();
        prop_assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len());
        prop_assert!(keys.iter().all(|key| !library_keys.contains(key)));
    }

    #[test]
    fn absolution_is_idempotent((library, takeout) in scene()) {
        let plan = Plan::new(&library, &takeout, judge(&library, &takeout), Layout::YearDay);
        let imported: Vec<Facts> = copies(&plan.actions(&Decisions::new()))
            .into_iter()
            .filter_map(|(from, to)| {
                let source = takeout.iter().find(|f| &f.path == from)?;
                Some(Facts { path: to.clone(), ..source.clone() })
            })
            .collect();
        let grown: Vec<Facts> = library.iter().cloned().chain(imported).collect();
        let again = judge(&grown, &takeout);
        prop_assert!(again.iter().all(|j| j.verdict != Verdict::Import));
    }
}

proptest! {
    #[test]
    fn places_round_trip_within_their_stored_precision(
        latitude in -90.0f64..=90.0, longitude in -180.0f64..=180.0, altitude in -500.0f64..9000.0
    ) {
        prop_assume!(latitude != 0.0 || longitude != 0.0);
        let place = Place::try_new(latitude, longitude, Some(altitude)).expect("in range");
        prop_assert!((place.latitude() - latitude).abs() < 1e-6);
        prop_assert!((place.longitude() - longitude).abs() < 1e-6);
        prop_assert!(place.altitude().is_some_and(|a| (a - altitude).abs() < 0.01));
    }

    #[test]
    fn nonsense_coordinates_never_become_places(latitude in any::<f64>(), longitude in any::<f64>()) {
        let sane = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
        if !sane {
            prop_assert!(Place::try_new(latitude, longitude, None).is_none());
        }
    }

    #[test]
    fn hashes_survive_a_trip_through_text(bytes in prop::array::uniform32(any::<u8>())) {
        let hash = ContentHash::from_bytes(bytes);
        prop_assert_eq!(ContentHash::parse_hex(&hash.to_string()), Some(hash));
    }

    #[test]
    fn hash_parsing_never_panics(text in "\\PC{0,80}") {
        let _parsed = ContentHash::parse_hex(&text);
    }

    #[test]
    fn exif_times_survive_a_trip_through_text(seconds in 0i64..4_102_444_800) {
        let stamp = UtcSecond::from_unix(seconds);
        let text = stamp.exif_text().expect("in range");
        let parsed = LocalSecond::parse_exif(&text).expect("own output parses");
        prop_assert_eq!(parsed.unix(), seconds);
    }

    #[test]
    fn exif_time_parsing_never_panics(text in "\\PC{0,40}") {
        let _parsed = LocalSecond::parse_exif(&text);
    }

    #[test]
    fn sidecar_matching_never_panics(media in "\\PC{0,40}", json in "\\PC{0,60}") {
        let _matched = is_sidecar_for(&media, &json);
    }

    #[test]
    fn a_name_always_matches_its_own_sidecars(stem in "[A-Za-z0-9_]{1,12}", extension in "(jpg|png|mp4)") {
        let media = format!("{stem}.{extension}");
        let plain = format!("{media}.json");
        let long = format!("{media}.supplemental-metadata.json");
        let other = format!("other_{media}.json");
        prop_assert!(is_sidecar_for(&media, &plain));
        prop_assert!(is_sidecar_for(&media, &long));
        prop_assert!(!is_sidecar_for(&media, &other));
    }

    #[test]
    fn each_look_alike_is_found_once_and_nothing_else(
        hash in any::<u64>(),
        flips in prop::collection::vec(prop::collection::btree_set(0u32..64, 0..=14), 0..20),
        distance in 0u32..12,
    ) {
        let hash = VisualHash::from_bits(hash);
        let flipped = |flips: &BTreeSet<u32>| {
            VisualHash::from_bits(flips.iter().fold(hash.bits(), |bits, flip| bits ^ (1 << flip)))
        };
        let pictures: Vec<_> = flips.iter().map(flipped).zip(0usize..).collect();
        let mut found: Vec<_> = Alike::within(distance, pictures.clone()).like(hash).collect();
        found.sort_unstable();
        let each = pictures.iter().filter(|(other, _)| hash.distance(*other) <= distance);
        prop_assert_eq!(found, each.map(|&(_, at)| at).collect::<Vec<_>>());
    }
}
