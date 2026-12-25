//! An import shaped like a real one: exports of three accounts, each in
//! zip parts, into a library of plain daily folders.

use std::path::Path;

use sin_core::{Action, Decisions, Doubt, Extras, Facts, Layout, Plan, UtcSecond, Verdict};
use sin_engine::{Scan, followed_layout};

use super::support;
use super::support::{
    World, android_video, copied, encode, gradient, jpeg, put, roots, run_quick, sidecar,
    with_exif, world, zip_of,
};

const YEAR: &str = "Takeout/Google Photos/Photos from 2024";
const ANN: &str = "ann.b/takeout-20250429T152021Z";
const BEN: &str = "ben.c/takeout-20250430T081500Z";

/// A part of an export, holding these files in the folder of a year.
fn part(world: &World, name: &str, files: &[(&str, &[u8])]) {
    let zip = world.takeout.path().join(name);
    put(world.takeout.path(), name, b"");
    let named: Vec<_> = files.iter().map(|(n, b)| (format!("{YEAR}/{n}"), *b)).collect();
    zip_of(&zip, &named.iter().map(|(name, bytes)| (name.as_str(), *bytes)).collect::<Vec<_>>());
}

fn found(world: &World) -> Scan {
    run_quick(&roots(world.library.path(), world.takeout.path()))
}

fn facts<'a>(scan: &'a Scan, end: &str) -> &'a Facts {
    let path = scan.takeout.iter().find(|facts| facts.path.to_string_lossy().ends_with(end));
    path.expect("a file of this name")
}

fn verdict<'a>(scan: &'a Scan, end: &str) -> &'a Verdict {
    let of = scan.judgements.iter().find(|j| j.takeout.to_string_lossy().ends_with(end));
    of.map(|judgement| &judgement.verdict).expect("a file of this name")
}

fn seconds(facts: &Facts) -> Option<i64> {
    facts.utc.map(UtcSecond::unix)
}

#[test]
fn an_accounts_details_never_reach_the_photo_of_another() {
    let world = world();
    let said = |taken, name: &str| sidecar(taken, &format!(r#","people":[{{"name":"{name}"}}]"#));
    let (ann, ben) = (said(1_710_000_000, "Ann"), said(1_720_000_000, "Ben"));
    part(
        &world,
        &format!("{ANN}-001.zip"),
        &[("a.jpg.json", ann.as_bytes()), ("b.jpg", &jpeg(9, 9, 3))],
    );
    part(&world, &format!("{BEN}-001.zip"), &[("a.jpg", &jpeg(9, 9, 1))]);
    part(
        &world,
        &format!("{BEN}-002.zip"),
        &[("a.jpg.json", ben.as_bytes()), ("b.jpg.json", ben.as_bytes())],
    );
    let scan = found(&world);
    let theirs = facts(&scan, "a.jpg");
    assert_eq!(seconds(theirs), Some(1_720_000_000), "from another part of the same export");
    assert_eq!(seconds(facts(&scan, "b.jpg")), None, "none rather than another account's");
    let told = &scan.keepsakes.brought[&theirs.path];
    assert_eq!(told.people, Extras::new(false, ["Ben"], []).people);
}

#[test]
fn an_album_of_one_account_lists_no_photo_of_another() {
    let world = world();
    let album = br#"{"title":"Paris","access":"protected","date":{"timestamp":"1"}}"#;
    let json = sidecar(1_710_000_000, "");
    let lists: [(&str, &[u8]); 2] = [
        ("Takeout/Google Photos/Paris/metadata.json", album),
        ("Takeout/Google Photos/Paris/a.jpg.json", json.as_bytes()),
    ];
    let into = |name: &str| {
        let zip = world.takeout.path().join(name);
        std::fs::create_dir_all(zip.parent().unwrap()).unwrap();
        zip_of(&zip, &lists);
    };
    into(&format!("{ANN}-001.zip"));
    part(
        &world,
        &format!("{BEN}-001.zip"),
        &[("a.jpg", &jpeg(9, 9, 1)), ("a.jpg.json", json.as_bytes())],
    );
    let albums = |scan: &Scan| scan.keepsakes.brought.values().any(|told| !told.albums.is_empty());
    assert!(!albums(&found(&world)));
    into(&format!("{BEN}-002.zip"));
    assert!(albums(&found(&world)), "its own does");
}

#[test]
fn a_motion_photos_clip_is_copied_only_where_no_photo_holds_it() {
    let world = world();
    let (held, lone) = (android_video(1_710_000_000), android_video(1_710_000_500));
    let moving = [jpeg(40, 30, 5), held.clone()].concat();
    part(
        &world,
        &format!("{ANN}-001.zip"),
        &[
            ("PXL_1.MP.jpg", &moving),
            ("PXL_1.MP", &held),
            ("PXL_2.MP.jpg", &jpeg(40, 30, 6)),
            ("PXL_2.MP~2", &lone),
        ],
    );
    let scan = found(&world);
    assert!(
        matches!(verdict(&scan, "PXL_1.MP"), Verdict::Redundant { of } if of.ends_with("PXL_1.MP.jpg"))
    );
    assert_eq!(*verdict(&scan, "PXL_2.MP~2"), Verdict::Import);
    let roots = roots(world.library.path(), world.takeout.path());
    let jobs = support::jobs_of(scan);
    let clip = jobs.iter().find(|job| job.from.ends_with(format!("{YEAR}/PXL_2.MP~2"))).unwrap();
    assert!(clip.to.ends_with("PXL_2.MP~2.mp4"), "{:?}", clip.to);
    assert!(copied(&roots, &jobs).iter().all(|outcome| outcome.result.is_ok()));
    assert_eq!(std::fs::read(world.library.path().join(&clip.to)).unwrap(), lone);
    let again = found(&world);
    assert!(again.judgements.iter().all(|j| !matches!(j.verdict, Verdict::Import)));
}

#[test]
fn empty_files_are_told_of_and_stand_for_nothing() {
    let world = world();
    put(world.library.path(), "2024-03-15/a.jpg", b"");
    put(world.takeout.path(), "a.jpg", &with_exif(&jpeg(40, 30, 1), "2024:03:15 10:20:30"));
    put(world.takeout.path(), "b.jpg", b"");
    let scan = found(&world);
    assert_eq!(*verdict(&scan, "a.jpg"), Verdict::Import);
    assert_eq!(scan.judgements.len(), 1, "an empty file is not imported");
    let mut empty: Vec<_> = scan.unreadable.iter().map(|file| file.path.clone()).collect();
    empty.sort();
    let mut expected =
        [world.library.path().join("2024-03-15/a.jpg"), world.takeout.path().join("b.jpg")];
    expected.sort();
    assert_eq!(empty, expected);
}

#[test]
fn a_whole_photo_is_offered_for_one_that_was_cut_short() {
    let world = world();
    let whole = with_exif(&encode(&gradient(400, 300)), "2024:03:15 10:20:30");
    put(world.library.path(), "2024-03-15/a.jpg", &whole[..whole.len() - 40]);
    put(world.takeout.path(), "a.jpg", &whole);
    let scan = found(&world);
    assert!(scan.library[0].cut_short);
    assert!(matches!(
        verdict(&scan, "a.jpg"),
        Verdict::Review { doubt: Doubt::Richer | Doubt::Burst, .. }
    ));
}

#[test]
fn of_one_photo_in_two_accounts_the_better_is_imported_once() {
    let world = world();
    let small = with_exif(&encode(&gradient(400, 300)), "2024:03:15 10:20:30");
    let large = with_exif(&encode(&gradient(1200, 900)), "2024:03:15 10:20:30");
    part(&world, &format!("{ANN}-001.zip"), &[("a.jpg", &small)]);
    part(&world, &format!("{BEN}-001.zip"), &[("a.jpg", &large)]);
    let scan = found(&world);
    let verdicts: Vec<_> = scan.judgements.iter().map(|j| &j.verdict).collect();
    assert!(matches!(verdicts[0], Verdict::Review { doubt: Doubt::Poorer, .. }), "{verdicts:?}");
    assert_eq!(*verdicts[1], Verdict::Import);
}

#[test]
fn photos_go_into_the_daily_folders_that_are_there() {
    let world = world();
    put(world.library.path(), "2024-03-15/mine.jpg", &jpeg(40, 30, 1));
    put(world.takeout.path(), "a.jpg", &with_exif(&jpeg(40, 30, 2), "2024:03:15 10:20:30"));
    let layout = followed_layout(world.library.path());
    assert_eq!(layout, Some(Layout::Day));
    let scan = found(&world);
    let plan = Plan::new(&scan.library, &scan.takeout, scan.judgements, layout.unwrap());
    let actions = plan.actions(&Decisions::new());
    assert!(matches!(&actions[..], [Action::Copy(job)] if job.to == Path::new("2024-03-15/a.jpg")));
}
