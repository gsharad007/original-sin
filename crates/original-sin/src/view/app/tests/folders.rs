//! The library's folders, from the Tools menu: adding one and taking one
//! out again.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, harness, library_app};
use crate::app::Cmd;
use crate::app::library::{Cmd as LibraryCmd, Purpose};

fn folders_menu() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.folders = vec![("/disk/old".into(), true), ("/stick".into(), false)];
    let mut harness = harness(app);
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label("Folders").hover();
    harness.run();
    harness
}

fn sent(harness: &Harness<'static, State>, wanted: impl Fn(&LibraryCmd) -> bool) -> bool {
    harness.state().sent.iter().any(|command| matches!(command, Cmd::Library(c) if wanted(c)))
}

#[test]
fn the_folders_are_listed_and_one_can_be_added() {
    let mut harness = folders_menu();
    harness.get_by_label("/lib (the library's own)");
    harness.get_by_label("/stick (not there)");
    harness.get_by_label("Add a folder\u{2026}").click();
    harness.run();
    assert!(sent(&harness, |c| matches!(c, LibraryCmd::PickFolder(Purpose::AddFolder))));
}

#[test]
fn an_added_folder_can_be_taken_out() {
    let mut harness = folders_menu();
    harness.get_by_label("/disk/old").hover();
    harness.run();
    harness.get_by_label("Take out of the library").click();
    harness.run();
    let taken = |c: &LibraryCmd| matches!(c, LibraryCmd::RemoveFolder { folder, .. } if folder.as_os_str() == "/disk/old");
    assert!(sent(&harness, taken));
}
