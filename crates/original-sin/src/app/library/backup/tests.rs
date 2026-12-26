use super::*;
use crate::app::library::testing::library;

mod places;

fn report(result: Result<Summary, String>) -> Report {
    let (library, folder) = ("/lib".into(), "/backup".into());
    Report { library, folder, when: "2026-12-09 10-00 UTC".into(), deep: false, result }
}

fn summary(added: usize, replaced: usize, unchanged: usize) -> Summary {
    Summary { added, replaced, unchanged, ..Summary::default() }
}

fn named(library: &Library) -> Vec<&str> {
    let places = library.backup_places().iter();
    places.filter_map(|place| place.folder.to_str()).collect()
}

/// Where the backup asked for goes, and whether every copy is compared.
fn sent(commands: &[Cmd]) -> Option<(&str, bool)> {
    match commands {
        [Cmd::Backup { to, deep, .. }] => Some((to.to_str()?, *deep)),
        _ => None,
    }
}

/// A library backed up to two folders.
fn twice() -> Library {
    let mut library = library(&["a.jpg"]);
    for folder in ["/one", "/two"] {
        let place = Place { folder: folder.into(), last: None };
        library.backups.add("/lib".into(), place);
    }
    library
}

fn ended(folder: &str, result: Result<Summary, String>) -> Msg {
    Msg::Done(Box::new(Report { folder: folder.into(), ..report(result) }))
}

#[test]
fn every_folder_is_backed_up_to_in_turn_and_told_of_together() {
    let mut library = twice();
    assert_eq!(sent(&library.backup(Msg::Run { deep: true })), Some(("/one", true)));
    assert!(library.backup(Msg::Run { deep: true }).is_empty(), "one is under way");
    let next = library.backup(ended("/one", Err("not plugged in".into())));
    assert_eq!(sent(&next), Some(("/two", true)));
    assert_eq!(library.backup(ended("/two", Ok(summary(1, 0, 0)))), []);
    let notice = library.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Nothing was backed up to /one: not plugged in"), "{notice}");
    assert!(notice.contains("Backed up to /two: 1 new"), "{notice}");
    let dated = library.backup_places().iter().map(|place| place.last.is_some());
    assert_eq!(dated.collect::<Vec<_>>(), [false, true]);
    assert_eq!(
        library.backups.newest(Path::new("/lib")).map(|one| one.folder.clone()),
        Some("/two".into())
    );
}

#[test]
fn a_backup_that_lacks_something_is_told_of_before_one_that_does_not() {
    let mut library = twice();
    drop(library.backup(Msg::Run { deep: false }));
    drop(library.backup(ended("/one", Ok(summary(1, 0, 0)))));
    let failed = vec![(PathBuf::from("a.jpg"), "full".to_owned())];
    drop(library.backup(ended("/two", Ok(Summary { failed, ..summary(1, 0, 0) }))));
    let notice = library.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("1 file could not be backed up: a.jpg (full)."), "{notice}");
    assert!(notice.contains("Backed up to /one: 1 new"), "{notice}");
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

#[test]
fn another_library_opened_meanwhile_is_not_backed_up_in_its_place() {
    let mut library = twice();
    drop(library.backup(Msg::Run { deep: false }));
    library.root = Some("/other".into());
    let next = library.backup(ended("/one", Ok(summary(1, 0, 0))));
    let same = Cmd::Backup { root: "/lib".into(), to: "/two".into(), deep: false };
    assert_eq!(next, [same]);
    assert_eq!(library.backup(ended("/two", Ok(summary(1, 0, 0)))), []);
}

#[test]
fn an_import_is_backed_up_at_once_only_if_the_user_wants_that() {
    let mut library = twice();
    let lib = Path::new("/lib");
    assert_eq!(library.back_up_after_import(lib), []);
    drop(library.backup(Msg::AfterImport(true)));
    assert_eq!(library.back_up_after_import(Path::new("/other")), []);
    library.root = None;
    assert_eq!(sent(&library.back_up_after_import(lib)), Some(("/one", false)), "not even open");
}

#[test]
fn an_import_that_ends_during_a_backup_is_backed_up_after_it() {
    let mut library = twice();
    drop(library.backup(Msg::AfterImport(true)));
    drop(library.backup(Msg::Run { deep: false }));
    assert_eq!(library.back_up_after_import(Path::new("/lib")), [], "one is under way");
    let ends = ["/one", "/two", "/one"].map(|folder| ended(folder, Ok(summary(1, 0, 0))));
    let next = ends.map(|end| sent(&library.backup(end)).map(|(to, _)| to.to_owned()));
    let wanted = [Some("/two"), Some("/one"), None].map(|to| to.map(str::to_owned));
    assert_eq!(next, wanted);
}

#[test]
fn an_import_that_cannot_be_backed_up_now_says_so() {
    let mut library = twice();
    library.backups.after_import = true;
    library.tasks.start(Kind::Restore, 0);
    library.notice = Some("Imported 2 files.".to_owned());
    assert_eq!(library.back_up_after_import(Path::new("/lib")), []);
    assert_eq!(
        library.notice.as_deref(),
        Some(
            "Imported 2 files. It is not backed up yet: Restoring from a backup has to finish \
                first."
        )
    );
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
    assert_eq!(named(&library), ["/backup"]);
}

#[test]
fn a_complete_backup_is_dated_and_the_next_goes_to_the_same_folder() {
    let mut library = library(&["a.jpg"]);
    drop(library.back_up_to("/backup".into()));
    assert_eq!(library.backup(Msg::Done(Box::new(report(Ok(summary(1, 0, 0)))))), []);
    assert!(!library.tasks.is_running(Kind::Backup));
    assert_eq!(library.backup_places()[0].last.as_deref(), Some(&*report(Err(String::new())).when));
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
    assert_eq!(library.backup_places()[0].last, None);
}

#[test]
fn what_is_told_names_the_counts_the_kept_copies_and_failures() {
    let whole = "Backed up to /backup: 12 new, 3 changed, 1,204 already there. ".to_owned()
        + NEW_READ
        + " The earlier copies of changed files are in .original-sin-backup.";
    assert_eq!(told(&report(Ok(summary(12, 3, 1_204)))), whole);
    let deep = Report { deep: true, ..report(Ok(summary(0, 1, 9))) };
    assert!(
        told(&deep).contains(ALL_READ) && told(&report(Ok(summary(3, 0, 0)))).ends_with(ALL_READ)
    );
    let stopped = told(&report(Ok(Summary { stopped: true, ..summary(1, 0, 0) })));
    assert_eq!(stopped, "Backup stopped. 1 file copied to /backup before it did.");
    let failed: Vec<_> =
        (0..7).map(|n| (PathBuf::from(format!("{n}.jpg")), "full".into())).collect();
    let said = told(&report(Ok(Summary { failed, ..summary(0, 0, 0) })));
    assert!(said.starts_with(
        "7 files could not be backed up: 0.jpg (full), 1.jpg (full), 2.jpg (full), \
            3.jpg (full), 4.jpg (full) and 2 more. Backed up to /backup: "
    ));
    assert_eq!(told(&report(Err("no disk".into()))), "Nothing was backed up to /backup: no disk");
}

#[test]
fn without_a_library_nothing_is_backed_up() {
    let mut closed = Library::default();
    assert_eq!(closed.back_up_to("/backup".into()), []);
    assert_eq!(closed.backup(Msg::Run { deep: false }), [Cmd::PickFolder(Purpose::Backup)]);
}
