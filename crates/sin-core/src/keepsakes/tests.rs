use super::*;
use crate::hash::ContentHash;
use crate::plan::CopyJob;
use crate::verdict::Tier;

fn said(of: &[(&str, Extras)]) -> Gains {
    of.iter().map(|(path, extras)| (path.into(), extras.clone())).collect()
}

fn judged(takeout: &str, verdict: Verdict) -> Judgement {
    Judgement { takeout: takeout.into(), verdict }
}

fn skipped(path: &str, why: SkipReason) -> Action {
    Action::Skip { path: path.into(), why }
}

fn covered(path: &str, by: &str) -> (Judgement, Action) {
    let (by, tier) = (PathBuf::from(by), Tier::Exact);
    let verdict = Verdict::Covered { by: by.clone(), tier };
    (judged(path, verdict), skipped(path, SkipReason::Covered { by, tier }))
}

fn redundant(path: &str, of: &str) -> (Judgement, Action) {
    let of = PathBuf::from(of);
    (
        judged(path, Verdict::Redundant { of: of.clone() }),
        skipped(path, SkipReason::Redundant { of }),
    )
}

fn copied(path: &str, to: &str) -> (Judgement, Action) {
    let content = ContentHash::from_bytes([1; 32]);
    let job = CopyJob {
        from: path.into(),
        to: to.into(),
        stamp: None,
        taken: None,
        content,
        bytes: 1,
        place: None,
        caption: None,
    };
    (judged(path, Verdict::Import), Action::Copy(job))
}

fn kept(doubt: Doubt, candidates: &[&str]) -> (Judgement, Action) {
    let candidates = candidates.iter().map(PathBuf::from).collect();
    (
        judged("t.jpg", Verdict::Review { doubt, candidates }),
        skipped("t.jpg", SkipReason::KeptOriginal),
    )
}

fn gains(
    brought: &[(&str, Extras)],
    known: &[(&str, Extras)],
    all: &[(Judgement, Action)],
) -> Gains {
    let (judgements, actions): (Vec<_>, Vec<_>) = all.iter().cloned().unzip();
    Keepsakes { brought: said(brought), known: said(known) }.gains(&judgements, &actions)
}

#[test]
fn what_is_said_goes_to_the_copy_or_to_the_photo_already_there() {
    let all = [copied("new.jpg", "2024/new.jpg"), covered("old.jpg", "mine.jpg")];
    let brought =
        [("new.jpg", Extras::new(true, [], [])), ("old.jpg", Extras::new(false, ["Ann"], []))];
    let expected = said(&[
        ("2024/new.jpg", Extras::new(true, [], [])),
        ("mine.jpg", Extras::new(false, ["Ann"], [])),
    ]);
    assert_eq!(gains(&brought, &[], &all), expected);
}

#[test]
fn a_photo_repeated_in_an_album_folder_gives_its_album_to_the_one_judged() {
    let all = [
        redundant("Paris/a.jpg", "2024/a.jpg"),
        covered("2024/a.jpg", "a.jpg"),
        redundant("Rome/a.jpg", "2024/a.jpg"),
    ];
    let brought = [
        ("Paris/a.jpg", Extras::new(false, [], ["Paris"])),
        ("Rome/a.jpg", Extras::new(false, [], ["Rome"])),
        ("2024/a.jpg", Extras::new(true, ["Ann"], [])),
    ];
    let expected = said(&[("a.jpg", Extras::new(true, ["Ann"], ["Paris", "Rome"]))]);
    assert_eq!(gains(&brought, &[], &all), expected);
}

#[test]
fn what_the_library_knows_is_not_gained_again() {
    let all = [covered("a.jpg", "a.jpg"), covered("b.jpg", "b.jpg")];
    let full = Extras::new(true, ["Ann", "Bo"], ["Paris"]);
    let brought = [("a.jpg", full.clone()), ("b.jpg", full.clone())];
    let known = [("a.jpg", Extras::new(false, ["ann"], ["Paris"])), ("b.jpg", full)];
    assert_eq!(gains(&brought, &known, &all), said(&[("a.jpg", Extras::new(true, ["Bo"], []))]));
}

#[test]
fn an_original_kept_gains_only_when_it_is_surely_the_same_photo() {
    let gained = |all: (Judgement, Action)| {
        !gains(&[("t.jpg", Extras::new(true, [], []))], &[], &[all]).is_empty()
    };
    assert!(gained(kept(Doubt::Richer, &["a.jpg"])));
    assert!(gained(kept(Doubt::Lookalike, &["a.jpg"])));
    assert!(!gained(kept(Doubt::Lookalike, &["a.jpg", "b.jpg"])));
    assert!(!gained(kept(Doubt::Burst, &["a.jpg"])));
}

#[test]
fn photos_undecided_or_out_of_sight_gain_nothing() {
    let brought = [("t.jpg", Extras::new(true, [], []))];
    let doubt = Doubt::Lookalike;
    let verdict = Verdict::Review { doubt, candidates: vec!["a.jpg".into()] };
    let waiting = Action::Decide { path: "t.jpg".into(), doubt, candidates: vec!["a.jpg".into()] };
    assert!(gains(&brought, &[], &[(judged("t.jpg", verdict), waiting)]).is_empty());
    for hidden in ["old.ZIP/a.jpg", ".picasaoriginals/a.jpg", "x/@eaDir/a.jpg"] {
        assert!(gains(&brought, &[], &[covered("t.jpg", hidden)]).is_empty(), "{hidden}");
    }
}
