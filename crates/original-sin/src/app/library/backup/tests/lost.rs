//! Backups that end before they are done.

use super::*;

#[test]
fn a_disk_that_dropped_out_is_told_of_first_and_the_next_is_still_backed_up_to() {
    let mut library = twice();
    drop(library.backup(Msg::Run { deep: false }));
    let lost = Summary { lost: true, ..summary(3, 0, 0) };
    assert_eq!(sent(&library.backup(ended("/one", Ok(lost)))), Some(("/two", true)));
    drop(library.backup(ended("/two", Ok(summary(1, 0, 0)))));
    let notice = library.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("/one went away before the backup was done. 3 files"), "{notice}");
    assert_eq!(dated(&library), [false, true]);
    let next = library.backup(Msg::Run { deep: false });
    assert_eq!(sent(&next), Some(("/one", true)), "not yet proven");
    let next = library.backup(ended("/one", Ok(summary(1, 0, 0))));
    assert_eq!(sent(&next), Some(("/two", false)), "every copy there was checked before");
}

#[test]
fn stopping_one_stops_those_after_it_and_one_may_go_alone() {
    let mut library = twice();
    drop(library.backup(Msg::Run { deep: false }));
    let stopped = Summary { stopped: true, ..summary(0, 0, 0) };
    assert_eq!(library.backup(ended("/one", Ok(stopped))), []);
    assert_eq!(sent(&library.backup(Msg::To("/two".into(), true))), Some(("/two", true)));
    assert_eq!(library.backup(ended("/two", Ok(summary(1, 0, 0)))), []);
    assert_eq!(library.backup(Msg::Forget("/one".into())), []);
    assert_eq!(named(&library), ["/two"]);
}
