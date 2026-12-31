//! The screen on which doubts are settled, and the choices over a list.

use super::*;

/// The doubts of a scan, listed to be settled.
fn reviewing(scan: sin_engine::Scan) -> Harness<'static, Model> {
    let mut model = found(scan);
    drop(model.step(Msg::Show(Filter::Only(Bucket::NeedsReview))));
    harness(model)
}

#[test]
fn a_file_of_the_queue_is_picked_by_a_click() {
    let mut harness = reviewing(common::scan_with(0, 0, 2));
    harness.get_by_label("d1.jpg").click();
    let picked = settled(&mut harness).and_then(|findings| findings.selected.clone());
    assert_eq!(picked, Some("t/d1.jpg".into()));
}

#[test]
fn those_no_better_are_left_out_together_only_when_there_are_any() {
    let button = |count: u8| format!("Keep mine where the new one is no better ({count})");
    let is_dim = |harness: &Harness<'static, Model>, count| {
        harness.get_by_label(&button(count)).accesskit_node().is_disabled()
    };
    let mut scan = common::scan_with(0, 0, 2);
    assert!(is_dim(&reviewing(common::scan_with(0, 0, 2)), 0));
    for judgement in &mut scan.judgements {
        let (doubt, candidates) = (sin_core::Doubt::Same, vec!["lib/shot.jpg".into()]);
        judgement.verdict = sin_core::Verdict::Review { doubt, candidates };
    }
    let mut harness = reviewing(scan);
    assert!(!is_dim(&harness, 2));
    harness.get_by_label(&button(2)).click();
    assert_eq!(settled(&mut harness).map(|findings| findings.tally.undecided), Some(0));
}

#[test]
fn photos_in_googles_bin_can_be_rejected_only_when_there_are_any() {
    let mut model = judged(1, 0, 0);
    let label = |count: u8| format!("Reject {count} in Google's bin");
    let none = harness(judged(1, 0, 0));
    assert!(none.get_by_label(&label(0)).accesskit_node().is_disabled());
    drop(model.step(Msg::DecideAll(Choice::KeepOriginal)));
    let bin = sin_core::Extras { is_trashed: true, ..sin_core::Extras::default() };
    drop(model.step(Msg::Weighed([("lib/kept.jpg".into(), bin)].into())));
    let mut harness = harness(model);
    harness.get_by_label(&label(1)).click();
    assert!(settled(&mut harness).is_some_and(|findings| findings.rejects_binned));
}

#[test]
fn a_zip_alone_is_not_offered_with_others() {
    let mut model = chosen();
    drop(model.step(Msg::PartsCounted("/takeout".into(), common::parts(1, vec![]))));
    let harness = harness(model);
    let all = harness.get_by_label("All zips of the export together");
    assert!(all.accesskit_node().is_disabled());
    for said in ["Only this one", "compared together"] {
        assert!(harness.query_by_label_contains(said).is_none(), "{said}");
    }
}

#[test]
fn a_scan_that_could_not_be_kept_says_so() {
    for unkept in [None, Some("the disk is full".to_owned())] {
        let is_kept = unkept.is_none();
        let harness = harness(found(sin_engine::Scan { unkept, ..common::scan_with(1, 0, 0) }));
        assert_eq!(harness.query_by_label("Not kept for next time").is_none(), is_kept);
    }
}

#[test]
fn a_preview_is_drawn_as_what_it_is_whatever_its_file_is_called() {
    let mut scan = common::scan_with(0, 0, 1);
    scan.library[0].path = "lib/shot.heic".into();
    let candidates = vec!["lib/shot.heic".into()];
    let doubt = sin_core::Doubt::Same;
    scan.judgements[0].verdict = sin_core::Verdict::Review { doubt, candidates };
    let mut harness = reviewing(scan);
    let findings = settled(&mut harness).expect("findings");
    let picked = findings.selected.clone().expect("picked");
    let beside = findings.beside(&picked).expect("beside");
    let shown = [(picked, ""), (beside, ".jpg")];
    for (path, _) in &shown {
        let ready = Msg::PreviewReady(path.clone(), Some(vec![0xff, 0xd8].into()));
        drop(harness.state_mut().step(ready));
    }
    harness.step();
    for (path, ending) in shown {
        let uri = format!("bytes://{}{ending}", path.display());
        assert!(harness.ctx.try_load_bytes(&uri).is_ok(), "{uri}");
    }
}

#[test]
fn a_photo_says_why_it_is_in_doubt_where_it_is_decided() {
    let harness = reviewing(common::scan_with(0, 0, 2));
    let why = harness.get_by_label("Why it is in doubt: same moment as 1 of your photos.").rect();
    let keep = harness.get_by_label_contains("Keep my original").rect();
    assert!(why.bottom() <= keep.top(), "read before choosing");
}

#[test]
fn the_careful_choices_come_first_and_each_says_how_many_it_settles() {
    let harness = reviewing(common::scan_with(0, 0, 3));
    let places = [
        "Import those of higher quality (0)",
        "Keep mine where the new one is no better (0)",
        "Keep all my originals (3)",
        "Import all of these (3)",
    ]
    .map(|label| harness.get_by_label(label).rect().min);
    let is_before = |a: egui::Pos2, b: egui::Pos2| (a.y, a.x) < (b.y, b.x);
    assert!(places.windows(2).all(|two| is_before(two[0], two[1])), "{places:?}");
}
