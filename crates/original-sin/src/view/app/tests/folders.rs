//! The library's folders, from the Tools menu: adding one and taking one
//! out again.

use egui_kittest::kittest::Queryable;

use super::*;
use crate::app::Cmd;
use crate::app::library::{Cmd as LibraryCmd, Purpose};

fn folders_menu() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.folders = vec![("/disk/old".into(), true), ("/stick".into(), false)];
    let mut harness = harness(app);
    hover_tool(&mut harness, "Folders");
    harness
}

fn sent(harness: &Harness<'static, State>, wanted: impl Fn(&LibraryCmd) -> bool) -> bool {
    asked_for(harness, |command| matches!(command, Cmd::Library(c) if wanted(c)))
}

#[test]
fn the_folders_are_listed_and_one_can_be_added() {
    let mut harness = folders_menu();
    harness.get_by_label("/lib (the library's own)");
    harness.get_by_label("/stick (away)");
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

#[test]
fn screen_size_copies_are_offered_and_say_what_they_take() {
    let mut harness = folders_menu();
    harness.state_mut().app.library.large.usage =
        sin_imaging::thumbs::Usage { files: 1200, bytes: 300 << 20 };
    harness.run();
    harness.get_by_label("1,200 copies, 300.0 MB on this computer");
    harness.get_by_label_contains("Keep screen-size copies").click();
    harness.run();
    assert!(harness.state().app.library.large.on);
}
