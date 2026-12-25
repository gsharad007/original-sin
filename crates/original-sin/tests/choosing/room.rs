//! Copying asks what the disk has free, and says what could not be read.

use super::*;

#[test]
fn copying_starts_only_when_the_disk_has_room() {
    let mut model = found(scan_with(2, 0, 0));
    drop(model.step(seen(None, Some(1999))));
    let look = model.step(Msg::AskCommit);
    assert!(matches!(&look[..], [Cmd::LookAt(library)] if library == Path::new("/photos")));
    assert_eq!(findings(&model).lacking(), Some(1));
    assert!(model.step(Msg::Commit).is_empty());
    assert_eq!(findings(&model).commit, Commit::Confirming, "still asking");
    let elsewhere = Seen { library: "/other".into(), layout: None, free: Some(5000) };
    drop(model.step(Msg::LibrarySeen(elsewhere)));
    assert_eq!(findings(&model).lacking(), Some(1), "another disk has nothing to do with it");
    drop(model.step(seen(None, Some(2000))));
    assert_eq!(findings(&model).lacking(), None);
    assert!(matches!(&model.step(Msg::Commit)[..], [Cmd::Absolve { jobs, .. }] if jobs.len() == 2));
}

#[test]
fn a_disk_that_does_not_say_what_it_has_free_is_tried() {
    let mut model = found(scan_with(1, 0, 0));
    drop(model.step(Msg::AskCommit));
    assert_eq!(findings(&model).lacking(), None);
    assert!(matches!(&model.step(Msg::Commit)[..], [Cmd::Absolve { .. }]));
}

#[test]
fn a_report_names_the_files_that_could_not_be_read() {
    let mut scan = scan_with(1, 0, 0);
    scan.unreadable.push(Unreadable::new("/photos/e.jpg", &"it is empty"));
    let mut model = found(scan);
    let unread = |commands: &[Cmd]| match commands {
        [Cmd::SaveReport { unreadable, .. }] => unreadable.len(),
        _ => 0,
    };
    assert_eq!(unread(&model.step(Msg::ExportReport)), 1);
    drop(model.step(Msg::AskCommit));
    drop(model.step(Msg::Commit));
    drop(model.step(Msg::Absolved(vec![])));
    assert_eq!(unread(&model.step(Msg::ExportReport)), 1, "after copying too");
}
