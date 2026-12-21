//! Writing details into the photos themselves from the Tools menu.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, asked_for, focused_on_a};
use crate::app::library as lib;

fn in_files_menu(harness: &mut Harness<'static, State>) {
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Details in files").hover();
    harness.run();
}

#[test]
fn writing_into_files_is_switched_on_and_done_once_from_the_tools_menu() {
    let mut harness = focused_on_a();
    in_files_menu(&mut harness);
    harness.get_by_label("Write details into the photos too").click();
    harness.run();
    assert!(harness.state().app.library.write_back.in_photos());
    if harness.query_by_label("Write into the chosen photos now").is_none() {
        in_files_menu(&mut harness);
    }
    harness.get_by_label("Write into the chosen photos now").click();
    harness.run();
    let asked = asked_for(
        &harness,
        |command| matches!(command, crate::app::Cmd::Library(lib::Cmd::WriteInto { items, .. }) if items.len() == 1),
    );
    assert!(asked, "sent {:?}", harness.state().sent);
}
