//! A comparison that is stopped, by the user or for another.

use super::*;

#[test]
fn a_comparison_the_user_stops_ends_until_asked_for_again() {
    let mut app = asking();
    let quick = || look("/backup", "/lib", false);
    assert_eq!(step(&mut app, Msg::Compared(quick(), Ok(None))), []);
    assert!(app.restore.as_ref().expect("open").stopped && app.library.tasks.is_empty());
    assert_eq!(step(&mut app, Msg::Again), [Cmd::Compare(quick())]);
    drop(step(&mut app, Msg::Compared(quick(), Ok(Some(found())))));
    drop(step(&mut app, Msg::Deep));
    assert_eq!(step(&mut app, Msg::Compared(look("/backup", "/lib", true), Ok(None))), []);
    let restore = app.restore.expect("open");
    let known = (restore.found, restore.deep, restore.stopped);
    assert_eq!(known, (Some(Ok(found())), false, false), "what was known before stays");
}

#[test]
fn a_folder_changed_and_changed_back_is_compared_once_the_first_stops() {
    let mut app = asking();
    for backup in ["/other", "/backup"] {
        assert_eq!(step(&mut app, Msg::Picked(End::Backup, backup.into())), [Cmd::Stop]);
    }
    let quick = || look("/backup", "/lib", false);
    assert_eq!(step(&mut app, Msg::Compared(quick(), Ok(None))), [Cmd::Compare(quick())]);
}
