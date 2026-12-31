mod stopping;

use super::*;
use crate::app::library::{self, Status};
use crate::app::tasks::{self, Kind};
use crate::app::{App, Cmd as AppCmd, Tab};
use crate::model::{self as merge, Side};

fn step(app: &mut App, msg: Msg) -> Vec<Cmd> {
    let restoring = |command| match command {
        AppCmd::Restore(command) => Some(command),
        _ => None,
    };
    app.step(msg.into()).into_iter().filter_map(restoring).collect()
}

fn look(backup: &str, library: &str, deep: bool) -> Look {
    Look { route: Route { backup: backup.into(), library: library.into() }, deep }
}

/// Files of the backup, each of ten bytes.
fn lot(files: &[&str]) -> Lot {
    Lot { files: files.iter().map(PathBuf::from).collect(), bytes: files.iter().map(|_| 10).sum() }
}

fn found() -> Found {
    let (missing, changed) = (lot(&["a.jpg", "b.jpg"]), lot(&["c.xmp"]));
    Found { missing, changed, same: 7, known: true, ..Found::default() }
}

/// An app that asks about bringing `/lib` back from `/backup`.
fn asking() -> App {
    let mut app = App::default();
    drop(app.step(merge::Msg::Picked(Side::Library, "/lib".into()).into()));
    app.library.status = Status::Open;
    app.library.tasks.finish(Kind::Open);
    let place = library::backup::Place { folder: "/backup".into(), last: None };
    app.library.backups.add("/lib".into(), place);
    assert_eq!(step(&mut app, Msg::Open), [Cmd::Compare(look("/backup", "/lib", false))]);
    app
}

/// The same, once the two have been compared.
fn compared() -> App {
    let mut app = asking();
    let answer = Msg::Compared(look("/backup", "/lib", false), Ok(Some(found())));
    assert_eq!(step(&mut app, answer), []);
    app
}

fn done(route: Route, result: Result<Summary, String>) -> Msg {
    Msg::Done(Box::new(Report { route, result }))
}

#[test]
fn a_library_with_a_backup_is_compared_with_it_at_once() {
    let app = compared();
    let restore = app.restore.expect("open");
    assert_eq!(restore.asked_for(), (2, 20), "only what is missing at first");
    assert!(!app.library.tasks.is_running(Kind::Restore));
}

#[test]
fn nothing_is_copied_before_it_is_agreed_to_and_then_only_what_was_asked_for() {
    let mut app = compared();
    assert_eq!(step(&mut app, Msg::Want(Part::Changed, true)), []);
    assert_eq!(step(&mut app, Msg::Want(Part::Missing, false)), []);
    let route = look("/backup", "/lib", false).route;
    let order = Order { missing: vec![], replacing: vec![PathBuf::from("c.xmp")] };
    assert_eq!(step(&mut app, Msg::Start), [Cmd::BringBack { route, order }]);
    assert_eq!(app.restore, None);
    assert!(app.library.tasks.is_running(Kind::Restore));
    assert!(
        !app.library.tasks.can_start(Kind::Backup) && !app.library.tasks.can_start(Kind::Organise)
    );
}

#[test]
fn with_nothing_asked_for_nothing_starts() {
    let mut app = compared();
    drop(step(&mut app, Msg::Want(Part::Missing, false)));
    drop(step(&mut app, Msg::Want(Part::Damaged, true)));
    assert_eq!(step(&mut app, Msg::Start), []);
    assert!(app.restore.is_some());
}

#[test]
fn looking_for_damage_keeps_what_was_ticked() {
    let mut app = compared();
    drop(step(&mut app, Msg::Want(Part::Changed, true)));
    let deep = look("/backup", "/lib", true);
    assert_eq!(step(&mut app, Msg::Deep), [Cmd::Compare(deep.clone())]);
    let damaged = Found { damaged: lot(&["d.jpg"]), ..found() };
    drop(step(&mut app, Msg::Compared(deep, Ok(Some(damaged)))));
    assert_eq!(app.restore.as_ref().map(Restore::asked_for), Some((3, 30)));
    drop(step(&mut app, Msg::Want(Part::Damaged, true)));
    assert_eq!(app.restore.as_ref().map(Restore::asked_for), Some((4, 40)));
}

#[test]
fn a_first_library_needs_both_folders_and_opens_once_restored() {
    let mut app = App::default();
    assert_eq!(step(&mut app, Msg::Open), []);
    assert_eq!(step(&mut app, Msg::Browse(End::Backup)), [Cmd::PickFolder(End::Backup)]);
    assert_eq!(step(&mut app, Msg::Picked(End::Backup, "/backup".into())), []);
    let compare = step(&mut app, Msg::Picked(End::Library, "/new".into()));
    let wanted = look("/backup", "/new", false);
    assert_eq!(compare, [Cmd::Compare(wanted.clone())]);
    drop(step(&mut app, Msg::Compared(wanted.clone(), Ok(Some(found())))));
    drop(step(&mut app, Msg::Start));
    let summary = Summary { added: 2, ..Summary::default() };
    let opened = app.step(done(wanted.route, Ok(summary)).into());
    assert!(
        matches!(opened.as_slice(), [AppCmd::Merge(_), AppCmd::Library(library::Cmd::Open { root, .. })] if root == "/new")
    );
    assert_eq!(app.library_root(), Some("/new".into()));
    let place = app.library.backup_places().first().map(|place| place.folder.clone());
    assert_eq!(place, Some("/backup".into()), "backed up there from now on");
    let said = app.library.notice.expect("told");
    assert_eq!(said, "2 files brought back from /backup, each read back and checked.");
}

#[test]
fn another_folder_picked_meanwhile_is_compared_instead() {
    let mut app = asking();
    let stopped = step(&mut app, Msg::Picked(End::Backup, "/other".into()));
    assert_eq!(stopped, [Cmd::Stop]);
    let late = Msg::Compared(look("/backup", "/lib", false), Ok(Some(found())));
    assert_eq!(step(&mut app, late), [Cmd::Compare(look("/other", "/lib", false))]);
    assert_eq!(app.restore.expect("open").found, None);
}

#[test]
fn closing_stops_the_comparison_and_drops_its_answer() {
    let mut app = asking();
    assert_eq!(step(&mut app, Msg::Close), [Cmd::Stop]);
    drop(step(&mut app, Msg::Open));
    assert_eq!(app.restore, None, "the last one has to stop first");
    let late = Msg::Compared(look("/backup", "/lib", false), Ok(None));
    assert_eq!(step(&mut app, late), []);
    assert_eq!((app.restore.is_none(), app.library.tasks.is_empty()), (true, true));
    let mut app = compared();
    assert_eq!(step(&mut app, Msg::Close), [], "nothing to stop");
}

#[test]
fn a_refusal_is_told_in_the_dialog() {
    let mut app = asking();
    let refused = Msg::Compared(look("/backup", "/lib", false), Err("not there".into()));
    drop(step(&mut app, refused));
    let restore = app.restore.expect("open");
    assert_eq!(restore.found, Some(Err("not there".into())));
    assert_eq!(restore.asked_for(), (0, 0));
}

#[test]
fn the_open_library_is_read_again_even_while_it_is_being_read() {
    let mut app = compared();
    drop(step(&mut app, Msg::Start));
    let route = look("/backup", "/lib", false).route;
    let summary = || Summary { replaced: 1, ..Summary::default() };
    let read = app.step(done(route.clone(), Ok(summary())).into());
    assert!(matches!(read.as_slice(), [AppCmd::Library(library::Cmd::Open { .. })]));
    assert!(app.library.notice.as_ref().is_some_and(|told| told.contains(sin_backup::KEPT_FOLDER)));
    let again = app.step(done(route, Ok(summary())).into());
    assert!(again.is_empty() && app.library.noticed, "read again once this reading ends");
}

#[test]
fn a_restore_that_brought_nothing_opens_nothing_and_says_why() {
    let mut app = compared();
    drop(step(&mut app, Msg::Start));
    let stop = app.step(tasks::Msg::Stop(Kind::Restore).into());
    assert!(matches!(stop.as_slice(), [AppCmd::Restore(Cmd::Stop)]));
    let route = || look("/backup", "/new", false).route;
    let failed = vec![(PathBuf::from("a.jpg"), "disk full".to_owned())];
    let summary = Summary { stopped: true, failed, ..Summary::default() };
    assert!(app.step(done(route(), Ok(summary)).into()).is_empty());
    let said = app.library.notice.clone().expect("told");
    let lacking = "1 file could not be brought back: a.jpg (disk full). Restore stopped. 0 files";
    assert!(said.starts_with(lacking) && said.contains(" from /backup"), "{said}");
    drop(app.step(done(route(), Err("not there".into())).into()));
    assert_eq!(app.library.notice.as_deref(), Some("Nothing was brought back: not there"));
}

#[test]
fn an_import_under_way_has_to_finish_first() {
    let mut app = compared();
    drop(step(&mut app, Msg::Start));
    app.tab = Tab::Import;
    drop(app.step(crate::app::Msg::UseSource("/takeout".into())));
    let route = look("/backup", "/new", false).route;
    let summary = Summary { added: 1, ..Summary::default() };
    assert!(app.step(done(route, Ok(summary)).into()).is_empty());
    assert_eq!(app.library_root(), Some("/lib".into()), "the import keeps its library");
    drop(step(&mut app, Msg::Open));
    assert_eq!(app.library.notice.as_deref(), Some("Finish the import first."));
}
