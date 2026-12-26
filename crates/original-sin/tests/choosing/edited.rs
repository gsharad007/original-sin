//! Leaving out versions edited in Google Photos.

use super::*;

const SECOND: i64 = 1_710_000_000;

/// An import of files of these names, all but the last two taken at one
/// second, and the last at an unknown time.
fn import(names: &[&str]) -> sin_engine::Scan {
    let count = u8::try_from(names.len()).expect("few");
    let mut scan = scan_with(count, 0, 0);
    for (at, name) in names.iter().enumerate() {
        scan.takeout[at].path = name.into();
        scan.judgements[at].takeout = name.into();
        scan.takeout[at].utc = Some(sin_core::UtcSecond::from_unix(SECOND));
    }
    scan
}

/// Where the copies to make come from.
fn copied(model: &Model) -> Vec<String> {
    let jobs = findings(model).jobs().into_iter();
    jobs.map(|job| job.from.to_string_lossy().into_owned()).collect()
}

#[test]
fn an_edited_version_is_left_out_only_where_its_original_comes() {
    let names = ["a/x.HEIC", "b/X-edited.jpg", "a/x(1)-edited.jpg", "a/y-edited.jpg", "a/y.jpg"];
    let mut scan = import(&names);
    scan.takeout[4].utc = Some(sin_core::UtcSecond::from_unix(SECOND + 1));
    let mut model = found(scan);
    assert_eq!(findings(&model).tally.edited, 1);
    let kept = model.step(Msg::LeaveOutEdited);
    assert!(matches!(kept.first(), Some(Cmd::KeepChoices { choices, .. }) if choices.len() == 1));
    assert_eq!(copied(&model), [names[0], names[2], names[3], names[4]]);
    assert_eq!(findings(&model).tally.edited, 0);
}

#[test]
fn an_edited_version_stays_when_the_original_does_not_come() {
    let names = ["x.jpg", "x-edited.jpg"];
    let mut model = found(import(&names));
    select(&mut model, names[0]);
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    drop(model.step(Msg::LeaveOutEdited));
    assert_eq!(copied(&model), [names[1]]);
    let mut scan = import(&names);
    let candidates = vec!["mine.jpg".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Burst, candidates };
    assert_eq!(findings(&found(scan)).tally.edited, 0, "not before the original is decided on");
}

#[test]
fn an_original_the_library_has_is_enough_and_one_without_a_time_is_none() {
    let names = ["x.jpg", "x-edited.jpg"];
    let mut scan = import(&names);
    let tier = sin_core::Tier::Exact;
    scan.judgements[0].verdict = Verdict::Covered { by: "mine.jpg".into(), tier };
    assert_eq!(findings(&found(scan)).tally.edited, 1);
    let mut scan = import(&names);
    scan.takeout.iter_mut().for_each(|facts| facts.utc = None);
    assert_eq!(findings(&found(scan)).tally.edited, 0);
}
