use std::ffi::OsStr;

use super::*;
use crate::facts::MediaKind;
use crate::verdict::Tier;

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
    let covered = Verdict::Covered { by: "mine.jpg".into(), tier: Tier::Exact };
    let files = [("a.jpg", covered), ("b.jpg", Verdict::Redundant { of: "a.jpg".into() })];
    let brought = ["a.jpg", "b.jpg"].map(|path| (path.into(), Choice::ImportTakeout));
    let actions = planned(&files, &Decisions::from(brought));
    let whys = [
        SkipReason::Covered { by: "mine.jpg".into(), tier: Tier::Exact },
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
        assert_eq!(plan.action(0, choice), plan.actions(&decisions).pop());
    }
    assert_eq!(plan.action(1, None), None);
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
