//! What copies would add is worked out beside the screen, once at a time.

use original_sin::model::gains_of;
use sin_core::Gains;

use super::*;

/// Three new photos, each in an album of its own.
fn albums() -> Model {
    let mut scan = scan_with(3, 0, 0);
    let told = |n: usize| Extras::new(false, [], [["Rome", "Oslo", "Nice"][n]]);
    let told = (0..3).map(|n| (format!("t/i{n}.jpg").into(), told(n)));
    scan.keepsakes.brought = told.collect();
    found(scan)
}

fn leave(model: &mut Model, path: &str) -> Vec<Cmd> {
    select(model, path);
    model.step(Msg::Decide(Choice::KeepOriginal))
}

fn weigh(commands: &[Cmd]) -> Option<Gains> {
    commands.iter().find_map(|command| match command {
        Cmd::Weigh(scan, actions) => Some(gains_of(scan, actions)),
        _ => None,
    })
}

fn counted(model: &Model) -> usize {
    findings(model).tally.brings.albums
}

#[test]
fn the_albums_brought_follow_the_choices_one_count_at_a_time() {
    let mut model = albums();
    assert_eq!(counted(&model), 3);
    let first = weigh(&leave(&mut model, "t/i0.jpg")).expect("counted again");
    assert!(weigh(&leave(&mut model, "t/i1.jpg")).is_none(), "one count is under way");
    let again = model.step(Msg::Weighed(first));
    assert_eq!(counted(&model), 3, "that was for the choices before");
    let second = weigh(&again).expect("counted for the choices now");
    assert!(model.step(Msg::Weighed(second)).is_empty());
    assert_eq!(counted(&model), 1);
    assert!(weigh(&leave(&mut model, "t/i2.jpg")).is_some(), "and the next time again");
}

#[test]
fn copying_never_goes_by_an_old_count() {
    let mut model = albums();
    let late = weigh(&leave(&mut model, "t/i0.jpg")).expect("counted again");
    drop(leave(&mut model, "t/i1.jpg"));
    drop(model.step(Msg::AskCommit));
    assert_eq!(counted(&model), 1, "counted at once");
    drop(model.step(Msg::Weighed(late)));
    assert_eq!(counted(&model), 1, "what comes late changes nothing");
    drop(model.step(Msg::Commit));
    let Screen::Absolving(absolving) = &model.screen else { panic!("copying") };
    assert_eq!(absolving.gains.len(), 1);
}

#[test]
fn an_old_count_is_never_taken_for_that_of_later_choices() {
    let mut model = albums();
    let late = weigh(&leave(&mut model, "t/i0.jpg")).expect("counted again");
    drop(model.step(Msg::AskCommit));
    drop(model.step(Msg::DropCommit));
    drop(leave(&mut model, "t/i1.jpg"));
    let again = weigh(&model.step(Msg::Weighed(late))).expect("counted once more");
    drop(model.step(Msg::Weighed(again)));
    assert_eq!(counted(&model), 1);
}

#[test]
fn choices_taken_up_again_are_not_undone_by_a_count_under_way() {
    let mut model = albums();
    let late = weigh(&leave(&mut model, "t/i0.jpg")).expect("counted again");
    let both = ["t/i0.jpg", "t/i1.jpg"].map(|path| (path.into(), Choice::KeepOriginal));
    drop(model.step(Msg::ChoicesFound(taken_up(both.into()))));
    assert_eq!(counted(&model), 1);
    drop(model.step(Msg::Weighed(late)));
    assert_eq!(counted(&model), 1, "that count was of one choice");
}
