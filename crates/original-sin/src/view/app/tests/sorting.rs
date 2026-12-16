//! Sort through: one photo at a time, kept, binned or made a favourite by
//! button, key or swipe, then what was sorted and the trash, asked first.

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Catalog, Flag};

use super::{State, harness};
use crate::app::App;
use crate::app::library::testing::entry;

/// Three photos shown newest first: a.jpg, bb.jpg, ccc.jpg.
fn three() -> App {
    let photos = [("ccc.jpg", "01"), ("bb.jpg", "02"), ("a.jpg", "03")];
    let photos = photos.map(|(name, day)| entry(name, &format!("2024:03:{day} 10:00:00")));
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(photos.into(), Albums::default()), None);
    app
}

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn sorting() -> Harness<'static, State> {
    let mut harness = harness(three());
    press(&mut harness, "\u{1f446} Sort through");
    harness
}

fn flag(harness: &Harness<'static, State>, name: &str) -> Flag {
    let catalog = &harness.state().app.library.catalog;
    let at = catalog.find(std::path::Path::new(name)).expect(name);
    catalog.get(at).map(|entry| entry.meta.flag).expect(name)
}

#[test]
fn photos_are_sorted_by_button_and_the_binned_go_to_the_trash_when_asked() {
    let mut harness = sorting();
    assert!(harness.query_by_label_contains("Photo 1 of 3").is_some());
    press(&mut harness, "\u{2716} Bin");
    assert_eq!(flag(&harness, "a.jpg"), Flag::Rejected);
    assert!(harness.query_by_label_contains("Photo 2 of 3").is_some());
    assert!(harness.query_by_label_contains("1 binned, freeing 5 B").is_some());
    press(&mut harness, "\u{2714} Keep");
    press(&mut harness, "\u{2665} Favourite");
    assert!(harness.state().app.library.viewer.is_none());
    assert!(harness.query_by_label("Sorted all 3 photos").is_some());
    press(&mut harness, "Move 1 photo to the trash\u{2026}");
    assert!(harness.query_by_label("Sorted all 3 photos").is_none());
    assert!(harness.query_by_label("Move a.jpg to the trash?").is_some());
}

fn key(harness: &mut Harness<'static, State>, key: Key) {
    harness.key_press(key);
    harness.run();
}

#[test]
fn arrows_sort_rather_than_step_and_going_back_undoes_the_choice() {
    let mut harness = sorting();
    key(&mut harness, Key::ArrowLeft);
    assert_eq!(flag(&harness, "a.jpg"), Flag::Rejected);
    key(&mut harness, Key::ArrowUp);
    let library = &harness.state().app.library;
    let bb = library.catalog.find(std::path::Path::new("bb.jpg")).expect("bb");
    assert!(library.catalog.get(bb).is_some_and(|entry| entry.meta.favorite));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    key(&mut harness, Key::Backspace);
    assert_eq!(
        (flag(&harness, "a.jpg"), flag(&harness, "bb.jpg")),
        (Flag::Unflagged, Flag::Unflagged)
    );
    key(&mut harness, Key::Escape);
    let library = &harness.state().app.library;
    assert!(library.viewer.is_none() && library.sorting.is_none(), "nothing sorted, nothing told");
}

/// Drags the photo from one point to another over a few frames.
fn drag(harness: &mut Harness<'static, State>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in 1..=4u8 {
        harness.hover_at(from + (to - from) * f32::from(step) / 4.0);
        harness.run();
    }
    harness.drop_at(to);
    harness.run();
}

#[test]
fn a_photo_swiped_far_enough_is_sorted_and_a_short_drag_springs_back() {
    let mut harness = sorting();
    let panel = harness.get_by_label("Info").rect().min.x;
    let middle = egui::pos2(panel / 2.0, 445.0);
    drag(&mut harness, middle, middle + egui::vec2(40.0, 0.0));
    let viewer = harness.state().app.library.viewer.clone().expect("still sorting");
    assert_eq!((viewer.pan, flag(&harness, "a.jpg")), ((0.0, 0.0), Flag::Unflagged));
    drag(&mut harness, middle, middle + egui::vec2(400.0, 0.0));
    assert_eq!(flag(&harness, "a.jpg"), Flag::Picked);
    drag(&mut harness, middle, middle - egui::vec2(400.0, 0.0));
    assert_eq!(flag(&harness, "bb.jpg"), Flag::Rejected);
    drag(&mut harness, middle, middle - egui::vec2(0.0, 300.0));
    assert_eq!(flag(&harness, "ccc.jpg"), Flag::Picked);
    assert!(harness.query_by_label("Sorted all 3 photos").is_some());
}
