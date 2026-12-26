//! Choosing what an import brings, and where it goes.
mod edited;
mod layouts;
mod repeated;
mod room;
mod weighing;

use std::path::{Path, PathBuf};

use super::common::{chosen, found, scan_with};
use original_sin::model::{
    Bucket, Cmd, Commit, Filter, Findings, Model, Msg, Preview, ScanEnd, Screen, Seen, Side, Stance,
};
use sin_core::{Choice, Decisions, Doubt, Extras, Layout, Verdict};
use sin_engine::Unreadable;

fn findings(model: &Model) -> &Findings {
    let Screen::Findings(findings) = &model.screen else {
        unreachable!("looking at what was found")
    };
    findings
}

fn listed(model: &Model) -> Vec<String> {
    let findings = findings(model);
    let rows = findings.visible.iter().filter_map(|&at| findings.row(at));
    rows.map(|(judgement, _)| judgement.takeout.to_string_lossy().replace('\\', "/")).collect()
}

fn seen(layout: Option<Layout>, free: Option<u64>) -> Msg {
    Msg::LibrarySeen(Seen { library: "/photos".into(), layout, free })
}

#[test]
fn words_typed_narrow_the_list_by_folder_day_kind_and_album() {
    let mut scan = scan_with(2, 1, 1);
    let paris = Extras::new(false, [], ["Paris 2019"]);
    scan.keepsakes.brought.insert("t/i1.jpg".into(), paris);
    let mut model = found(scan);
    let narrowed = |model: &mut Model, words: &str| {
        drop(model.step(Msg::Narrow(words.into())));
        listed(model)
    };
    assert_eq!(narrowed(&mut model, "paris"), ["t/i1.jpg"]);
    assert_eq!(narrowed(&mut model, "2024-03 PHOTO"), ["t/d0.jpg"]);
    assert_eq!(narrowed(&mut model, "T/I"), ["t/i0.jpg", "t/i1.jpg"]);
    assert_eq!(narrowed(&mut model, "video").len(), 0);
    assert_eq!(narrowed(&mut model, " ").len(), 4);
    drop(narrowed(&mut model, "t/i1"));
    drop(model.step(Msg::Show(Filter::Only(Bucket::ToImport))));
    assert_eq!(listed(&model), ["t/i1.jpg"], "the words stay for another kind");
}

#[test]
fn everything_listed_that_is_open_can_be_left_out_or_brought() {
    let mut model = found(scan_with(3, 1, 2));
    drop(model.step(Msg::Narrow("t/i0".into())));
    let kept = model.step(Msg::DecideListed(Choice::KeepOriginal));
    let tally = findings(&model).tally;
    assert_eq!((tally.copies, tally.left_out, tally.undecided), (2, 1, 2));
    let [Cmd::KeepChoices { choices, .. }, Cmd::Weigh(..)] = &kept[..] else {
        panic!("choices are kept")
    };
    assert_eq!(choices.len(), 1);
    assert_eq!((&choices[0].path, choices[0].choice), (&"t/i0.jpg".into(), Choice::KeepOriginal));
    drop(model.step(Msg::Narrow(String::new())));
    drop(model.step(Msg::DecideListed(Choice::ImportTakeout)));
    let tally = findings(&model).tally;
    assert_eq!((tally.copies, tally.left_out, tally.undecided), (5, 0, 0));
}

fn select(model: &mut Model, path: &str) {
    drop(model.step(Msg::Select(path.into())));
}

fn picked(model: &Model) -> Option<&Path> {
    findings(model).selected.as_deref()
}

#[test]
fn a_new_file_picked_is_left_out_and_the_next_is_picked() {
    let mut model = found(scan_with(3, 1, 0));
    select(&mut model, "t/i0.jpg");
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(picked(&model), Some(Path::new("t/i1.jpg")));
    let is_picked = |path: &str| findings(&model).is_picked(Path::new(path));
    assert!(is_picked("t/i1.jpg") && !is_picked("t/i0.jpg"));
    let (_, action) = findings(&model).row(1).expect("the first new one");
    assert_eq!(Stance::of(action), Stance::LeftOut);
    select(&mut model, "t/i2.jpg");
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(picked(&model), Some(Path::new("t/i2.jpg")), "the last stays picked");
    select(&mut model, "t/c0.jpg");
    assert_eq!(findings(&model).tally.left_out, 2);
    drop(model.step(Msg::Decide(Choice::ImportTakeout)));
    assert_eq!(findings(&model).tally.copies, 1, "one the library has is never copied");
    assert_eq!(picked(&model), Some(Path::new("t/c0.jpg")));
}

#[test]
fn the_row_above_or_below_is_picked_within_the_list() {
    let mut model = found(scan_with(3, 0, 0));
    let near = |model: &Model, after| findings(model).neighbour(after);
    assert_eq!(near(&model, true), Some("t/i0.jpg".into()), "the first to start with");
    select(&mut model, "t/i1.jpg");
    assert_eq!(near(&model, true), Some("t/i2.jpg".into()));
    assert_eq!(near(&model, false), Some("t/i0.jpg".into()));
    select(&mut model, "t/i2.jpg");
    assert_eq!(near(&model, true), Some("t/i2.jpg".into()));
    select(&mut model, "t/i0.jpg");
    assert_eq!(near(&model, false), Some("t/i0.jpg".into()));
    drop(model.step(Msg::Narrow("nowhere".into())));
    assert_eq!(near(&model, true), None);
}

#[test]
fn choices_made_before_are_taken_up_again() {
    let mut model = found(scan_with(2, 0, 2));
    let before = [("t/i0.jpg", Choice::KeepOriginal), ("t/d0.jpg", Choice::ImportTakeout)];
    let before: Decisions = before.map(|(path, choice)| (PathBuf::from(path), choice)).into();
    drop(model.step(Msg::ChoicesFound(before)));
    let tally = findings(&model).tally;
    assert_eq!((tally.copies, tally.left_out, tally.undecided), (2, 1, 1));
}

#[test]
fn a_poorer_version_is_shown_with_the_better_one() {
    let mut scan = scan_with(2, 0, 0);
    let candidates = vec!["t/i1.jpg".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Poorer, candidates };
    let mut model = found(scan);
    let asked = model.step(Msg::Show(Filter::Only(Bucket::NeedsReview)));
    let loads = |command: &Cmd| match command {
        Cmd::LoadPreview { path, .. } => path.clone(),
        other => panic!("only previews are read: {other:?}"),
    };
    let asked: Vec<_> = asked.iter().map(loads).collect();
    assert_eq!(asked, [PathBuf::from("t/i0.jpg"), "t/i1.jpg".into()]);
    drop(model.step(Msg::PreviewReady("t/i1.jpg".into(), Some(vec![1].into()))));
    drop(model.step(Msg::PreviewReady("t/other.jpg".into(), None)));
    let findings = findings(&model);
    assert!(matches!(&findings.beside, Preview::Ready(path, _) if path == Path::new("t/i1.jpg")));
    assert!(matches!(&findings.preview, Preview::Loading(path) if path == Path::new("t/i0.jpg")));
    assert_eq!(findings.better_than(Path::new("t/i1.jpg")), None);
}

#[test]
fn choosing_for_all_in_doubt_picks_the_next_still_to_decide() {
    let mut scan = scan_with(0, 0, 3);
    let candidates = vec!["a.jpg".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Richer, candidates };
    let mut model = found(scan);
    select(&mut model, "t/d0.jpg");
    drop(model.step(Msg::ImportAllRicher));
    assert_eq!(picked(&model), Some(Path::new("t/d1.jpg")));
    drop(model.step(Msg::DecideAll(Choice::KeepOriginal)));
    assert_eq!(picked(&model), None, "none is left");
}

#[test]
fn keys_never_choose_for_a_file_that_is_not_listed() {
    let mut model = found(scan_with(2, 0, 3));
    select(&mut model, "t/i0.jpg");
    drop(model.step(Msg::Narrow("t/i".into())));
    assert_eq!(picked(&model), Some(Path::new("t/i0.jpg")));
    drop(model.step(Msg::Narrow("t/i1".into())));
    assert_eq!(picked(&model), None);
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert!(findings(&model).decisions.is_empty());
    drop(model.step(Msg::Narrow(String::new())));
    drop(model.step(Msg::Show(Filter::Only(Bucket::NeedsReview))));
    drop(model.step(Msg::Narrow("t/d1".into())));
    assert_eq!(picked(&model), Some(Path::new("t/d1.jpg")), "reviewing goes on in the list");
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(picked(&model), None, "others in doubt are not listed");
}

#[test]
fn what_a_doubt_was_compared_with_is_kept_with_the_choice() {
    let mut scan = scan_with(0, 1, 1);
    let (mine, poorer) = (scan.library[0].clone(), scan.takeout[1].path.clone());
    let candidates = vec![mine.path.clone()];
    scan.judgements[1].verdict = Verdict::Review { doubt: Doubt::Richer, candidates };
    let mut model = found(scan);
    drop(model.step(Msg::Select(poorer)));
    let kept = model.step(Msg::Decide(Choice::KeepOriginal));
    let Some(Cmd::KeepChoices { choices, .. }) = kept.first() else { panic!("kept") };
    assert_eq!(choices[0].beside, [mine.content]);
}

#[test]
fn reviewing_starts_at_the_first_in_doubt_and_other_lists_keep_the_file_picked() {
    let mut model = found(scan_with(2, 0, 3));
    select(&mut model, "t/i1.jpg");
    drop(model.step(Msg::Show(Filter::Only(Bucket::ToImport))));
    assert_eq!(picked(&model), Some(Path::new("t/i1.jpg")));
    select(&mut model, "t/d2.jpg");
    drop(model.step(Msg::Show(Filter::Only(Bucket::NeedsReview))));
    assert_eq!(picked(&model), Some(Path::new("t/d0.jpg")));
}
