use super::*;
use crate::app::library::testing::library;

fn report(result: Result<Summary, String>) -> Report {
    let (library, folder) = ("/lib".into(), "/backup".into());
    Report { library, folder, when: "2026-12-09 10-00 UTC".into(), result }
}

fn summary(added: usize, replaced: usize, unchanged: usize) -> Summary {
    Summary { added, replaced, unchanged, ..Summary::default() }
}

#[test]
fn the_first_backup_asks_for_a_folder_and_remembers_it() {
    let mut library = library(&["a.jpg"]);
    let asked = library.backup(Msg::Run { deep: false });
    assert_eq!(asked, [Cmd::PickFolder(Purpose::Backup)]);
    let started = library.back_up_to("/backup".into());
    let wanted = Cmd::Backup { root: "/lib".into(), to: "/backup".into(), deep: false };
    assert_eq!(started, [wanted]);
    assert!(library.tasks.is_running(Kind::Backup));
    assert_eq!(library.backup_place().map(|p| p.folder.clone()), Some("/backup".into()));
}

#[test]
fn a_complete_backup_is_dated_and_the_next_goes_to_the_same_folder() {
    let mut library = library(&["a.jpg"]);
    drop(library.back_up_to("/backup".into()));
    assert_eq!(library.backup(Msg::Done(Box::new(report(Ok(summary(1, 0, 0)))))), []);
    assert!(!library.tasks.is_running(Kind::Backup));
    assert_eq!(library.backup_place().and_then(|p| p.last.clone()).as_deref(), Some("2026-12-09"));
    let deep = Cmd::Backup { root: "/lib".into(), to: "/backup".into(), deep: true };
    assert_eq!(library.backup(Msg::Run { deep: true }), [deep]);
    assert_eq!(library.backup(Msg::Choose), [Cmd::PickFolder(Purpose::Backup)]);
}

#[test]
fn a_backup_with_failures_or_stopped_is_not_dated() {
    let mut library = library(&["a.jpg"]);
    drop(library.back_up_to("/backup".into()));
    let failed = Summary { failed: vec![("a.jpg".into(), "disk full".into())], ..summary(0, 0, 0) };
    drop(library.backup(Msg::Done(Box::new(report(Ok(failed))))));
    let stopped = Summary { stopped: true, ..summary(0, 0, 0) };
    drop(library.backup(Msg::Done(Box::new(report(Ok(stopped))))));
    drop(library.backup(Msg::Done(Box::new(report(Err("gone".into()))))));
    assert_eq!(library.backup_place().and_then(|p| p.last.clone()), None);
}

#[test]
fn what_is_told_names_the_counts_the_kept_copies_and_failures() {
    let done = told(&report(Ok(summary(12, 3, 1_204))));
    assert_eq!(
        done,
        "Backed up to /backup: 12 new, 3 changed, 1,204 already there. Every copy was read \
            back and checked. The earlier copies of changed files are in .original-sin-backup."
    );
    let stopped = told(&report(Ok(Summary { stopped: true, ..summary(1, 0, 0) })));
    assert_eq!(stopped, "Backup stopped. 1 file copied to /backup before it did.");
    let failed: Vec<_> =
        (0..7).map(|n| (PathBuf::from(format!("{n}.jpg")), "full".into())).collect();
    let said = told(&report(Ok(Summary { failed, ..summary(0, 0, 0) })));
    assert!(said.ends_with(
        " 7 files could not be backed up: 0.jpg (full), 1.jpg (full), 2.jpg (full), \
            3.jpg (full), 4.jpg (full) and 2 more."
    ));
    assert_eq!(told(&report(Err("no disk".into()))), "Nothing was backed up: no disk");
}

#[test]
fn without_a_library_nothing_is_backed_up() {
    let mut closed = Library::default();
    assert_eq!(closed.back_up_to("/backup".into()), []);
    assert_eq!(closed.backup(Msg::Run { deep: false }), [Cmd::PickFolder(Purpose::Backup)]);
}
