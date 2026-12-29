//! What Google's bin says of photos, and doubles that are no better.

use sin_core::Gains;

use super::room::copying;
use super::*;

/// Two new files, the second in Google's bin, and gains for a photo of the
/// library that is there too.
fn binned() -> (Model, Gains) {
    let mut scan = scan_with(2, 0, 0);
    let bin = Extras { is_trashed: true, ..Extras::default() };
    scan.keepsakes.brought.insert("t/i1.jpg".into(), bin.clone());
    (found(scan), [("lib/kept.jpg".into(), bin)].into())
}

#[test]
fn a_new_file_in_googles_bin_says_so() {
    let (model, _) = binned();
    let told = |path: &str| findings(&model).told(Path::new(path)).is_binned;
    assert_eq!((told("t/i0.jpg"), told("t/i1.jpg")), (false, true));
}

#[test]
fn a_photo_in_googles_bin_is_rejected_only_if_the_user_wants_that() {
    let (mut model, gains) = binned();
    drop(model.step(Msg::DecideAll(Choice::KeepOriginal)));
    drop(model.step(Msg::Weighed(gains)));
    drop(model.step(Msg::DecideAll(Choice::ImportTakeout)));
    let tally = |model: &Model| {
        let tally = findings(model).tally;
        (tally.binned, tally.brings.rejected)
    };
    let before = tally(&model);
    drop(model.step(Msg::RejectBinned(!findings(&model).rejects_binned)));
    let after = tally(&model);
    assert_eq!((before.0, after.0), (1, 1), "how many there are is told either way");
    assert_eq!(before.1 + after.1, 1);
}

#[test]
fn copying_rejects_what_is_in_googles_bin_only_if_the_user_wants_that() {
    for rejects in [false, true] {
        let (mut model, gains) = binned();
        drop(model.step(Msg::DecideAll(Choice::KeepOriginal)));
        drop(model.step(Msg::Weighed(gains.clone())));
        drop(model.step(Msg::RejectBinned(rejects)));
        assert_eq!(copying(&mut model).gains, if rejects { gains } else { Gains::new() });
    }
}

#[test]
fn doubles_that_are_no_better_are_left_out_together() {
    let mut scan = scan_with(1, 0, 3);
    let candidates = vec!["mine.jpg".into()];
    for (judgement, doubt) in scan
        .judgements
        .iter_mut()
        .filter(|judgement| matches!(judgement.verdict, Verdict::Review { .. }))
        .zip([Doubt::Same, Doubt::Same, Doubt::Burst])
    {
        judgement.verdict = Verdict::Review { doubt, candidates: candidates.clone() };
    }
    let mut model = found(scan);
    assert_eq!(findings(&model).same_pending(), 2);
    drop(model.step(Msg::KeepAllSame));
    let tally = findings(&model).tally;
    assert_eq!((findings(&model).same_pending(), tally.undecided, tally.copies), (0, 1, 1));
}

#[test]
fn how_sharp_two_files_are_is_measured_for_the_one_picked() {
    let mut scan = scan_with(0, 0, 1);
    let candidates =
        vec![scan.library.first().map_or_else(|| "mine.jpg".into(), |f| f.path.clone())];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Same, candidates };
    let mut model = found(scan);
    let asked = model.step(Msg::Select("t/d0.jpg".into()));
    let is_measured =
        |c: &Cmd| matches!(c, Cmd::Measure { path, .. } if path == Path::new("t/d0.jpg"));
    assert!(asked.iter().any(is_measured), "{asked:?}");
    drop(model.step(Msg::Measured("t/d0.jpg".into(), [9, 4])));
    drop(model.step(Msg::Measured("t/other.jpg".into(), [1, 2])));
    assert_eq!(findings(&model).looks.sharpness, Some([9, 4]), "that of another is not shown");
}

#[test]
fn all_zips_are_read_together_unless_the_user_says_no() {
    let mut model = chosen();
    drop(model.step(Msg::PartsCounted("/takeout".into(), super::super::common::parts(2, vec![]))));
    let only = |model: &Model| (model.setup_snapshot().whole, model.setup_snapshot().again);
    assert_eq!(only(&model), (true, false));
    drop(model.step(Msg::BringWhole(false)));
    drop(model.step(Msg::ReadAgain(true)));
    assert_eq!(only(&model), (false, true));
    let asked = model.step(Msg::StartScan);
    let [Cmd::Scan(request)] = &asked[..] else { panic!("a scan: {asked:?}") };
    assert_eq!((request.whole, request.again), (false, true));
}
