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

/// The same, the first of them still to be decided on.
fn undecided(names: &[&str]) -> sin_engine::Scan {
    let mut scan = import(names);
    let candidates = vec!["mine.jpg".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Burst, candidates };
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
    assert_eq!(
        findings(&found(undecided(&names))).tally.edited,
        0,
        "not before the original is decided on"
    );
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

fn leave_out(model: &mut Model, name: &str) -> Vec<Cmd> {
    select(model, name);
    model.step(Msg::Decide(Choice::KeepOriginal))
}

#[test]
fn an_edited_version_comes_after_all_once_its_original_is_left_out() {
    let names = ["x.jpg", "x-edited.jpg", "y.jpg", "y-edited.jpg"];
    let mut model = found(import(&names));
    drop(model.step(Msg::LeaveOutEdited));
    let kept = leave_out(&mut model, names[0]);
    assert_eq!(copied(&model), names[1..3]);
    let Some(Cmd::KeepChoices { choices, .. }) = kept.first() else { panic!("kept: {kept:?}") };
    let out: Vec<_> = choices.iter().map(|chosen| chosen.path.as_path()).collect();
    assert_eq!(out, [Path::new(names[0]), Path::new(names[3])], "also when opened again");
    let y = findings(&model).scan.takeout[2].content;
    assert_eq!(choices[1].beside, [y]);
}

#[test]
fn an_edited_version_the_user_left_out_stays_out() {
    let names = ["x.jpg", "x-edited.jpg"];
    let mut model = found(import(&names));
    let kept = leave_out(&mut model, names[1]);
    let of_itself =
        |cmd: &Cmd| matches!(cmd, Cmd::KeepChoices { choices, .. } if choices[0].beside.is_empty());
    assert!(kept.first().is_some_and(of_itself));
    drop(leave_out(&mut model, names[0]));
    assert_eq!(copied(&model), Vec::<String>::new());
    let mut model = found(import(&names));
    drop(model.step(Msg::LeaveOutEdited));
    drop(model.step(Msg::DecideListed(Choice::KeepOriginal)));
    assert_eq!(copied(&model), Vec::<String>::new(), "both were chosen for together");
}

#[test]
fn an_edited_version_left_out_before_comes_when_its_original_now_does_not() {
    let names = ["x.jpg", "x-edited.jpg"];
    let left = || sin_engine::Kept {
        decisions: [(names[1].into(), Choice::KeepOriginal)].into(),
        for_original: [names[1].into()].into(),
    };
    let mut model = found(import(&names));
    drop(model.step(Msg::ChoicesFound(left())));
    assert_eq!(copied(&model), [names[0]]);
    drop(leave_out(&mut model, names[0]));
    assert_eq!(copied(&model), [names[1]]);
    let mut model = found(undecided(&names));
    drop(model.step(Msg::ChoicesFound(left())));
    assert_eq!(copied(&model), [names[1]], "not decided on yet");
    assert_eq!(findings(&model).tally.copies, 1);
}
