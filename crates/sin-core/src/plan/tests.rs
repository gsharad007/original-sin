use std::ffi::OsStr;
use std::path::Path;

use super::*;
use crate::facts::MediaKind;

fn file(path: &str, label: u8) -> Facts {
    let kind = path.rsplit('.').next().and_then(MediaKind::from_extension);
    Facts::bare(path.into(), kind.unwrap_or(MediaKind::Photo), ContentHash::from_bytes([label; 32]))
}

fn planned(verdicts: &[(&str, Verdict)], decisions: &Decisions) -> Vec<Action> {
    let takeout: Vec<Facts> =
        verdicts.iter().zip(1..).map(|((path, _), n)| file(path, n)).collect();
    let judged = |(path, verdict): &(&str, Verdict)| Judgement {
        takeout: (*path).into(),
        verdict: verdict.clone(),
    };
    let judgements = verdicts.iter().map(judged).collect();
    Plan::new(&[], &takeout, judgements, Layout::Day).actions(decisions)
}

/// The names of the copies, none for what is not copied.
fn names(actions: &[Action]) -> Vec<Option<&str>> {
    let name = |action| match action {
        &Action::Copy(CopyJob { ref to, .. }) => to.file_name().and_then(OsStr::to_str),
        _ => None,
    };
    actions.iter().map(name).collect()
}

fn doubted() -> Verdict {
    Verdict::Review { doubt: Doubt::Burst, candidates: vec!["mine.jpg".into()] }
}

#[test]
fn a_new_file_left_out_is_not_copied_and_renames_no_other() {
    let new = [("a/x.jpg", Verdict::Import), ("b/x.jpg", Verdict::Import)];
    assert_eq!(names(&planned(&new, &Decisions::new())), [Some("x.jpg"), Some("x_1.jpg")]);
    let left = planned(&new, &Decisions::from([("a/x.jpg".into(), Choice::KeepOriginal)]));
    assert_eq!(left[0], Action::Skip { path: "a/x.jpg".into(), why: SkipReason::LeftOut });
    assert_eq!(names(&left), [None, Some("x_1.jpg")]);
    let brought = Decisions::from([("a/x.jpg".into(), Choice::ImportTakeout)]);
    assert_eq!(names(&planned(&new, &brought)), [Some("x.jpg"), Some("x_1.jpg")]);
}

#[test]
fn a_file_the_library_or_another_stands_for_is_never_copied() {
    let covered = Verdict::Covered { by: "mine.jpg".into() };
    let files = [("a.jpg", covered), ("b.jpg", Verdict::Redundant { of: "a.jpg".into() })];
    let brought = ["a.jpg", "b.jpg"].map(|path| (path.into(), Choice::ImportTakeout));
    let actions = planned(&files, &Decisions::from(brought));
    let whys = [
        SkipReason::Covered { by: "mine.jpg".into() },
        SkipReason::Redundant { of: "a.jpg".into() },
    ];
    let skipped = ["a.jpg", "b.jpg"].into_iter().zip(whys);
    let skipped: Vec<Action> =
        skipped.map(|(path, why)| Action::Skip { path: path.into(), why }).collect();
    assert_eq!(actions, skipped);
}

#[test]
fn one_file_is_planned_as_it_is_among_all() {
    let judgement = Judgement { takeout: "a.jpg".into(), verdict: doubted() };
    let plan = Plan::new(&[], &[file("a.jpg", 1)], vec![judgement], Layout::Day);
    for choice in [None, Some(Choice::ImportTakeout), Some(Choice::KeepOriginal)] {
        let decisions = choice.map(|choice| ("a.jpg".into(), choice)).into_iter().collect();
        assert_eq!(plan.action(0, &decisions), plan.actions(&decisions).pop());
    }
    assert_eq!(plan.action(1, &Decisions::new()), None);
}

#[test]
fn new_files_are_named_before_those_in_doubt() {
    let both = [("a/x.jpg", doubted()), ("b/x.jpg", Verdict::Import)];
    assert_eq!(names(&planned(&both, &Decisions::new())), [None, Some("x.jpg")]);
    let brought = Decisions::from([("a/x.jpg".into(), Choice::ImportTakeout)]);
    assert_eq!(names(&planned(&both, &brought)), [Some("x_1.jpg"), Some("x.jpg")]);
}

#[test]
fn a_clip_gets_a_name_that_programs_know() {
    let new = ["PXL.MP", "PXL.mp~2", "PXL.mp4"].map(|path| (path, Verdict::Import));
    let named = planned(&new, &Decisions::new());
    assert_eq!(names(&named), [Some("PXL.MP.mp4"), Some("PXL.mp~2.mp4"), Some("PXL.mp4")]);
}

#[test]
fn a_copy_gets_the_name_a_file_had_before_the_bin() {
    let new =
        [("d/.trashed-1744119046-PXL_1.jpg", Verdict::Import), (".trashed-x.jpg", Verdict::Import)];
    let named = planned(&new, &Decisions::new());
    assert_eq!(names(&named), [Some("PXL_1.jpg"), Some(".trashed-x.jpg")]);
}

fn same_as(first: &str) -> Verdict {
    Verdict::Redundant { of: first.into() }
}

fn left_out(paths: &[&str]) -> Decisions {
    paths.iter().map(|path| (path.into(), Choice::KeepOriginal)).collect()
}

fn skipped_for(path: &str, of: &str) -> Action {
    Action::Skip { path: path.into(), why: SkipReason::Redundant { of: of.into() } }
}

#[test]
fn another_copy_of_a_file_left_out_takes_its_place_and_name() {
    let files = [
        ("ann/x.jpg", Verdict::Import),
        ("ben/x_y.jpg", same_as("ann/x.jpg")),
        ("cat/x.jpg", same_as("ann/x.jpg")),
    ];
    let planned = |left: &[&str]| planned(&files, &left_out(left));
    assert_eq!(names(&planned(&[])), [Some("x.jpg"), None, None]);
    let actions = planned(&["ann/x.jpg"]);
    assert_eq!(names(&actions), [None, Some("x.jpg"), None]);
    assert!(matches!(&actions[1], Action::Copy(job) if job.from == Path::new("ben/x_y.jpg")));
    assert_eq!(actions[2], skipped_for("cat/x.jpg", "ben/x_y.jpg"));
    let all = planned(&["ann/x.jpg", "ben/x_y.jpg", "cat/x.jpg"]);
    assert_eq!(names(&all), [None, None, None]);
    assert_eq!(all[1], skipped_for("ben/x_y.jpg", "ann/x.jpg"));
}

#[test]
fn a_clip_is_copied_only_when_no_photo_that_holds_it_is() {
    for photo in [Verdict::Import, doubted()] {
        let files = [
            ("a.jpg", photo),
            ("a.mp", same_as("a.jpg")),
            ("b/a.mp", same_as("a.mp")),
            ("c.mp", Verdict::Import),
        ];
        let undecided = planned(&files, &Decisions::new());
        assert_eq!(undecided[1], skipped_for("a.mp", "a.jpg"));
        assert_eq!(undecided[2], skipped_for("b/a.mp", "a.jpg"));
        let kept = planned(&files, &left_out(&["a.jpg"]));
        assert_eq!(names(&kept), [None, Some("a.mp.mp4"), None, Some("c.mp.mp4")]);
        let neither = planned(&files, &left_out(&["a.jpg", "a.mp"]));
        assert_eq!(names(&neither), [None, None, Some("a.mp_1.mp4"), Some("c.mp.mp4")]);
    }
}

#[test]
fn only_what_may_be_copied_is_open_and_choices_tell_on_what_is_tied() {
    let covered = Verdict::Covered { by: "mine.jpg".into() };
    let files = [
        ("new.jpg", Verdict::Import),
        ("new2.jpg", same_as("new.jpg")),
        ("doubt.jpg", doubted()),
        ("doubt2.jpg", same_as("doubt.jpg")),
        ("mine.jpg", covered),
        ("mine2.jpg", same_as("mine.jpg")),
        ("mine.mp4", same_as("mine.jpg")),
    ];
    let takeout: Vec<Facts> = files.iter().map(|(path, _)| file(path, 1)).collect();
    let judged = files.map(|(path, verdict)| Judgement { takeout: path.into(), verdict });
    let plan = Plan::new(&[], &takeout, judged.into(), Layout::Day);
    let open: Vec<usize> = (0..8).filter(|&at| plan.is_open(at)).collect();
    assert_eq!(open, [0, 1, 2]);
    assert_eq!((plan.tied(1), plan.tied(0)), (vec![0, 1], vec![0, 1]));
    assert_eq!(plan.tied(6), [4, 5, 6]);
}

#[test]
fn a_file_stood_for_by_one_not_planned_is_left_to_that_one() {
    let alone = planned(&[("b.jpg", same_as("gone.jpg"))], &Decisions::new());
    assert_eq!(alone, [skipped_for("b.jpg", "gone.jpg")]);
}
