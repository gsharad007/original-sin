//! Backing up from the Tools menu: choosing a folder, then running again.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::backup::Place;
use crate::app::library::{Cmd as LibraryCmd, Purpose};
use crate::app::tasks::Kind;

fn backup_menu(place: Option<Place>) -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(Kind::Export);
    if let Some(place) = place {
        app.library.backups.insert("/lib".into(), place);
    }
    let mut harness = harness(app);
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label("Backup").hover();
    harness.run();
    harness
}

fn backed_up_to(harness: &Harness<'static, State>) -> Vec<(String, bool)> {
    let sent = harness.state().sent.iter();
    sent.filter_map(|command| match command {
        Cmd::Library(LibraryCmd::Backup { to, deep, .. }) => {
            Some((to.display().to_string(), *deep))
        }
        _ => None,
    })
    .collect()
}

#[test]
fn the_first_backup_asks_for_a_folder() {
    let mut harness = backup_menu(None);
    harness.get_by_label("Back up to a folder\u{2026}").click();
    harness.run();
    let asked =
        harness.state().sent.iter().any(|command| {
            matches!(command, Cmd::Library(LibraryCmd::PickFolder(Purpose::Backup)))
        });
    assert!(asked);
}

#[test]
fn a_chosen_folder_is_shown_and_backed_up_to_again() {
    let place = Place { folder: "/disk/photos".into(), last: Some("2026-12-01".into()) };
    let mut harness = backup_menu(Some(place));
    harness.get_by_label("Last backed up in full 2026-12-01");
    harness.get_by_label_contains("/disk/photos");
    harness.get_by_label("Check every copy, then back up").click();
    harness.run();
    assert_eq!(backed_up_to(&harness), [("/disk/photos".to_owned(), true)]);
    assert!(harness.state().app.library.tasks.is_running(Kind::Backup));
}

#[test]
fn a_backup_never_finished_says_so() {
    let place = Place { folder: "/disk/photos".into(), last: None };
    let mut harness = backup_menu(Some(place));
    harness.get_by_label("Not backed up in full yet");
    harness.get_by_label("Back up to another folder\u{2026}").click();
    harness.run();
    assert_eq!(backed_up_to(&harness), []);
    let asked =
        harness.state().sent.iter().any(|command| {
            matches!(command, Cmd::Library(LibraryCmd::PickFolder(Purpose::Backup)))
        });
    assert!(asked);
}
