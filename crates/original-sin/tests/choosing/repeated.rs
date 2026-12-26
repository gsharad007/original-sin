//! Choices for photos that the import holds more than once.

use super::*;

/// A new photo in one account, again in another, with its clip.
fn repeated() -> Model {
    let mut scan = scan_with(3, 0, 0);
    let names = ["ann/a.jpg", "ben/a.jpg", "ann/a.mp"];
    for ((facts, judgement), name) in scan.takeout.iter_mut().zip(&mut scan.judgements).zip(names) {
        facts.path = name.into();
        judgement.takeout = name.into();
        if name != "ann/a.jpg" {
            judgement.verdict = Verdict::Redundant { of: "ann/a.jpg".into() };
        }
    }
    scan.takeout[2].kind = sin_core::MediaKind::Video;
    found(scan)
}

/// Where the copies to make come from.
fn copied(model: &Model) -> Vec<PathBuf> {
    findings(model).jobs().into_iter().map(|job| job.from).collect()
}

/// What is still copied once all listed of these words and kind is left
/// out.
fn left(words: &str, kind: Bucket) -> Vec<PathBuf> {
    let mut model = repeated();
    drop(model.step(Msg::Narrow(words.into())));
    drop(model.step(Msg::Show(Filter::Only(kind))));
    drop(model.step(Msg::DecideListed(Choice::KeepOriginal)));
    copied(&model)
}

#[test]
fn a_photo_left_out_is_left_out_with_its_copies_and_its_clip() {
    let mut model = repeated();
    select(&mut model, "ann/a.jpg");
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(copied(&model).len(), 0);
    select(&mut model, "ben/a.jpg");
    drop(model.step(Msg::Decide(Choice::ImportTakeout)));
    assert_eq!(copied(&model), [PathBuf::from("ben/a.jpg")]);
}

#[test]
fn an_account_left_out_leaves_its_photos_to_the_other_account() {
    assert_eq!(left("ann/", Bucket::ToImport), [PathBuf::from("ben/a.jpg")]);
    let none = left("", Bucket::ToImport);
    assert_eq!(none.len(), 0, "the copy that this list does not show is meant too");
}

#[test]
fn a_clip_goes_with_its_photo_even_when_the_words_do_not_find_it() {
    assert_eq!(left("a.jpg", Bucket::ToImport), Vec::<PathBuf>::new());
}

#[test]
fn duplicates_left_out_leave_the_photo_itself() {
    assert_eq!(left("", Bucket::Duplicate), [PathBuf::from("ann/a.jpg")]);
}

#[test]
fn a_photo_in_doubt_left_out_after_all_leaves_its_clip_to_be_brought() {
    let mut scan = scan_with(2, 0, 0);
    let candidates = vec!["mine.jpg".into()];
    scan.judgements[1].verdict = Verdict::Review { doubt: Doubt::Burst, candidates };
    let [clip, photo] = [0, 1].map(|at| scan.takeout[at].path.clone());
    scan.takeout[0].kind = sin_core::MediaKind::Video;
    let clip = clip.with_extension("mp");
    scan.takeout[0].path = clip.clone();
    scan.judgements[0].takeout = clip.clone();
    scan.judgements[0].verdict = Verdict::Redundant { of: photo.clone() };
    let mut model = found(scan);
    for (choice, brought) in [(Choice::ImportTakeout, &photo), (Choice::KeepOriginal, &clip)] {
        drop(model.step(Msg::Select(photo.clone())));
        drop(model.step(Msg::Decide(choice)));
        assert_eq!(copied(&model).iter().collect::<Vec<_>>(), [brought]);
    }
}

#[test]
fn a_poorer_version_left_out_is_kept_with_the_better_one_it_was_compared_with() {
    let mut scan = scan_with(2, 0, 0);
    let better = scan.takeout[1].clone();
    let candidates = vec![better.path];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Poorer, candidates };
    let mut model = found(scan);
    let kept = model.step(Msg::DecideAll(Choice::KeepOriginal));
    let Some(Cmd::KeepChoices { choices, .. }) = kept.first() else { panic!("kept") };
    assert_eq!(choices[0].beside, [better.content]);
}

#[test]
fn the_next_in_doubt_is_the_one_below_then_round_from_the_first() {
    let mut model = found(scan_with(1, 0, 3));
    let next = |model: &Model, after: &str| findings(model).next_pending(Some(Path::new(after)));
    let doubts = ["t/d0.jpg", "t/d1.jpg", "t/d2.jpg"];
    let after = doubts.map(|path| next(&model, path));
    assert_eq!(after, [1, 2, 0].map(|at: usize| Some(doubts[at].into())));
    drop(model.step(Msg::Select(doubts[1].into())));
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(next(&model, doubts[0]), Some(doubts[2].into()));
}

/// A photo of the import that is a poorer version of another there.
fn poorer() -> Model {
    let mut scan = scan_with(3, 0, 0);
    let candidates = vec!["t/i1.jpg".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Poorer, candidates };
    found(scan)
}

/// What was chosen for the poorer version, and what is kept of why.
fn of_poorer(model: &mut Model, msgs: Vec<Msg>) -> Option<(Choice, usize)> {
    let kept: Vec<Cmd> = msgs.into_iter().flat_map(|msg| model.step(msg)).collect();
    let kept = kept.into_iter().rev().find_map(|command| match command {
        Cmd::KeepChoices { choices, .. } => Some(choices),
        _ => None,
    });
    let chosen = kept?.into_iter().find(|chosen| chosen.path == Path::new("t/i0.jpg"));
    chosen.map(|chosen| (chosen.choice, chosen.beside.len()))
}

/// Picks a file and chooses for it.
fn choose(path: &str, choice: Choice) -> Vec<Msg> {
    vec![Msg::Select(path.into()), Msg::Decide(choice)]
}

#[test]
fn a_poorer_version_is_asked_about_again_once_the_better_one_is_left_out() {
    let mut model = poorer();
    let poor = choose("t/i0.jpg", Choice::KeepOriginal);
    assert_eq!(of_poorer(&mut model, poor), Some((Choice::KeepOriginal, 1)));
    let other = choose("t/i2.jpg", Choice::KeepOriginal);
    assert_eq!(of_poorer(&mut model, other), Some((Choice::KeepOriginal, 1)));
    let better = choose("t/i1.jpg", Choice::KeepOriginal);
    assert_eq!(of_poorer(&mut model, better), None);
    assert_eq!(findings(&model).tally.undecided, 1);
    let poor = choose("t/i0.jpg", Choice::KeepOriginal);
    assert_eq!(of_poorer(&mut model, poor), Some((Choice::KeepOriginal, 0)), "for no other");
}

#[test]
fn both_versions_left_out_together_or_one_brought_are_not_asked_about_again() {
    let mut model = poorer();
    let all =
        vec![Msg::DecideListed(Choice::KeepOriginal), Msg::DecideListed(Choice::KeepOriginal)];
    assert_eq!(of_poorer(&mut model, all), Some((Choice::KeepOriginal, 0)));
    let mut model = poorer();
    let brought = choose("t/i0.jpg", Choice::ImportTakeout).into_iter();
    let both = brought.chain(choose("t/i1.jpg", Choice::KeepOriginal)).collect();
    assert_eq!(of_poorer(&mut model, both), Some((Choice::ImportTakeout, 0)));
}

#[test]
fn choices_made_before_are_taken_up_again() {
    let mut model = found(scan_with(2, 0, 2));
    let before = [("t/i0.jpg", Choice::KeepOriginal), ("t/d0.jpg", Choice::ImportTakeout)];
    let before: Decisions = before.map(|(path, choice)| (PathBuf::from(path), choice)).into();
    drop(model.step(Msg::ChoicesFound(taken_up(before))));
    let tally = findings(&model).tally;
    assert_eq!((tally.copies, tally.left_out, tally.undecided), (2, 1, 1));
}
