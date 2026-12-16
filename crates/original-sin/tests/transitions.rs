//! How each merge screen answers the messages it gets.
mod common;

use std::path::Path;

use original_sin::model::{Cmd, Model, Msg, Preview, ScanEnd, Screen, Side, is_previewable};
use sin_engine::{Phase, Progress};

const fn ticking() -> Progress {
    Progress { phase: Phase::Comparing, done: 2, total: 5 }
}

fn chosen() -> Model {
    let mut model = Model::default();
    drop(model.step(Msg::Picked(Side::Library, "/photos".into())));
    drop(model.step(Msg::Picked(Side::Takeout, "/takeout".into())));
    model
}

fn scanning() -> Model {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    model
}

fn absolving() -> Model {
    let mut model = scanning();
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(common::scan_with(2, 0, 0))))));
    drop(model.step(Msg::AskCommit));
    drop(model.step(Msg::Commit));
    model
}

#[test]
fn scanning_remembers_progress_and_cancels_once() {
    let mut model = scanning();
    drop(model.step(Msg::Progress(ticking())));
    let first = model.step(Msg::CancelRequested);
    let second = model.step(Msg::CancelRequested);
    assert!(matches!(first.as_slice(), [Cmd::Cancel]));
    assert!(second.is_empty());
    let Screen::Scanning(screen) = &model.screen else { panic!("still scanning") };
    assert_eq!(screen.under_way.progress, Some(ticking()));
    assert!(screen.under_way.cancelling);
}

#[test]
fn a_cancelled_or_failed_scan_returns_to_setup() {
    let mut cancelled = scanning();
    drop(cancelled.step(Msg::ScanEnded(ScanEnd::Cancelled)));
    assert!(matches!(cancelled.screen, Screen::Setup(_)));
    let mut failed = scanning();
    drop(failed.step(Msg::ScanEnded(ScanEnd::Failed("disk".into()))));
    assert!(matches!(failed.screen, Screen::Setup(_)));
}

#[test]
fn absolving_remembers_progress_and_cancels_once() {
    let mut model = absolving();
    drop(model.step(Msg::Progress(ticking())));
    let first = model.step(Msg::CancelRequested);
    let second = model.step(Msg::CancelRequested);
    assert!(matches!(first.as_slice(), [Cmd::Cancel]));
    assert!(second.is_empty());
    let Screen::Absolving(screen) = &model.screen else { panic!("still absolving") };
    assert_eq!(screen.under_way.progress, Some(ticking()));
    assert!(screen.under_way.cancelling);
}

#[test]
fn absolving_finishes_when_the_outcomes_arrive() {
    let mut model = absolving();
    drop(model.step(Msg::Absolved(vec![])));
    assert!(matches!(model.screen, Screen::Finished(_)));
}

#[test]
fn a_preview_belongs_only_to_its_own_photo() {
    let own = Path::new("a.jpg");
    let other = Path::new("b.jpg");
    assert!(!Preview::Nothing.is_for(own));
    assert!(Preview::Loading(own.into()).is_for(own));
    assert!(Preview::Ready(own.into(), vec![1u8].into()).is_for(own));
    assert!(Preview::Failed(own.into()).is_for(own));
    assert!(!Preview::Failed(own.into()).is_for(other));
}

#[test]
fn only_still_picture_types_are_previewable() {
    assert!(is_previewable(Path::new("a.JPG")));
    assert!(is_previewable(Path::new("a.webp")));
    assert!(!is_previewable(Path::new("a.mp4")));
    assert!(!is_previewable(Path::new("jpg")));
}
