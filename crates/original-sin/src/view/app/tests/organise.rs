//! Moving, renaming and binning photos, each asked first.

use eframe::egui::{Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::Flag;
use sin_library::organise::Job;

use super::{State, a_meta, focused_on_a, harness, library_app};
use crate::app::library as lib;
use crate::app::library::tools::Purpose;

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn key(harness: &mut Harness<'static, State>, key: Key) {
    harness.key_press(key);
    harness.run();
}

/// The file job sent to the shell, if any.
fn job(harness: &Harness<'static, State>) -> Option<Job> {
    harness.state().sent.iter().find_map(|command| match command {
        crate::app::Cmd::Library(lib::Cmd::Organise { job, .. }) => Some(job.clone()),
        _ => None,
    })
}

fn right_click(harness: &mut Harness<'static, State>, photo: &str) {
    harness.get_by_role_and_label(Role::Button, photo).click_secondary();
    harness.run();
}

#[test]
fn the_photo_menu_asks_where_to_move_it() {
    let mut harness = harness(library_app());
    right_click(&mut harness, "b.jpg");
    press(&mut harness, "Move to folder\u{2026}");
    let asked = harness.state().sent.iter().any(|command| {
        matches!(command, crate::app::Cmd::Library(lib::Cmd::PickFolder(Purpose::MoveTo)))
    });
    assert!(asked, "sent {:?}", harness.state().sent);
}

#[test]
fn delete_asks_before_anything_goes_to_the_trash() {
    let mut harness = focused_on_a();
    key(&mut harness, Key::Delete);
    harness.get_by_label("Move a.jpg to the trash?");
    key(&mut harness, Key::X);
    assert_eq!(a_meta(&harness).flag, Flag::Picked, "keys go to the dialog alone");
    key(&mut harness, Key::Escape);
    assert!(!harness.state().app.library.organising.asking() && job(&harness).is_none());
    right_click(&mut harness, "a.jpg");
    press(&mut harness, "Move to trash\u{2026} (Del)");
    press(&mut harness, "Move to trash");
    assert_eq!(job(&harness), Some(Job::Trash(vec!["a.jpg".into()])));
    assert_eq!(harness.state().app.library.catalog.len(), 2);
}

#[test]
fn files_stay_put_while_an_export_reads_them() {
    let mut harness = harness(library_app());
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    key(&mut harness, Key::Delete);
    key(&mut harness, Key::Enter);
    assert!(job(&harness).is_none());
    harness.get_by_label("Exporting has to finish first.");
    harness.get_by_label("Move a.jpg to the trash?");
}

#[test]
fn enter_says_yes_and_cancel_says_no() {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let mut harness = harness(app);
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    key(&mut harness, Key::Delete);
    press(&mut harness, "Cancel");
    assert!(job(&harness).is_none());
    key(&mut harness, Key::Delete);
    key(&mut harness, Key::Enter);
    assert!(job(&harness).is_some());
    assert!(harness.state().app.library.viewer.is_none(), "Enter did not also open a photo");
}

#[test]
fn f2_renames_with_a_preview_and_says_what_is_wrong() {
    let mut harness = focused_on_a();
    key(&mut harness, Key::F2);
    harness.get_by_label("Rename photo");
    harness.get_by_label("Nothing would change.");
    harness.get_by_role_and_label(Role::TextInput, "New name").type_text("b");
    harness.run();
    harness.get_by_label("b.jpg is already in the library.");
    harness.get_by_role_and_label(Role::TextInput, "New name").type_text("each");
    harness.run();
    harness.get_by_label("a.jpg becomes beach.jpg");
    press(&mut harness, "Rename");
    assert_eq!(job(&harness), Some(Job::Relocate(vec![("a.jpg".into(), "beach.jpg".into())])));
}

#[test]
fn many_photos_are_renamed_by_a_pattern() {
    let mut harness = focused_on_a();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    key(&mut harness, Key::F2);
    harness.get_by_label("Rename 3 photos");
    harness.get_by_label_contains("2024-03-02-0001.jpg");
    let field = harness.get_by_role_and_label(Role::TextInput, "New name");
    field.click();
    harness.run();
    key(&mut harness, Key::Enter);
    let Some(Job::Relocate(moves)) = job(&harness) else { panic!("no rename") };
    assert_eq!(moves.len(), 3);
}

#[test]
fn a_long_rename_shows_the_first_few_names() {
    let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg", "f.jpg"];
    let mut app = crate::app::App::default();
    app.library = crate::app::library::testing::library(&names);
    app.library.selected = (0..names.len()).collect();
    let mut harness = harness(app);
    key(&mut harness, Key::F2);
    harness.get_by_label("Rename 6 photos");
    harness.get_by_label_contains("and 2 more");
}

#[test]
fn a_virtual_copy_is_made_from_the_menu_and_removed_from_the_edit_panel() {
    let mut harness = focused_on_a();
    right_click(&mut harness, "a.jpg");
    harness.get_by_label("Edits").hover();
    harness.run();
    press(&mut harness, "Make virtual copy (Ctrl+')");
    assert_eq!(harness.state().app.library.catalog.len(), 4);
    harness.get_by_role_and_label(Role::Button, "a.jpg (copy 1)");
    let mut harness = super::retouch::editing_a();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Quote);
    harness.run();
    super::retouch::press(&mut harness, "Remove this copy\u{2026}");
    harness.get_by_label("Remove a.jpg (copy 1)?");
    harness.state_mut().app.library.tasks.finish(crate::app::tasks::Kind::Export);
    press(&mut harness, "Remove");
    assert_eq!(job(&harness), Some(Job::Forget(vec![("a.jpg".into(), vec![1])])));
    assert_eq!(harness.state().app.library.catalog.len(), 3);
}
