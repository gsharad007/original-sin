//! The finder, the bar for several chosen photos, and the panels' keys.

use super::*;
use crate::app::library::looks::Looks;

fn typed(harness: &mut Harness<'static, State>, text: &str) {
    harness.event(egui::Event::Text(text.into()));
    harness.run();
}

#[test]
fn a_few_letters_and_enter_do_an_action() {
    let mut harness = focused_on_a();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    typed(&mut harness, "turn left");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(a_meta(&harness).rotation.turns(), 3);
    assert!(harness.state().app.palette.is_none());
}

#[test]
fn the_finder_goes_to_albums_and_searches_photos() {
    let mut harness = harness(idle_app());
    harness.key_press(Key::F1);
    harness.run();
    typed(&mut harness, "trip");
    harness.get_by_label_contains("Album \u{b7}").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Album("Trip".into()));
    typed(&mut harness, "?");
    typed(&mut harness, "zebra");
    harness.key_press(Key::ArrowDown);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().app.library.query, "zebra");
    press(&mut harness, "Clear the search");
    assert_eq!(harness.state().app.library.query, "");
}

#[test]
fn escape_closes_the_finder_and_nothing_else() {
    let mut harness = focused_on_a();
    let chosen = harness.state().app.library.selected.clone();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().app.palette.is_none());
    assert_eq!(harness.state().app.library.selected, chosen);
}

#[test]
fn several_chosen_photos_bring_a_bar_that_changes_them_all() {
    let mut harness = harness(idle_app());
    assert!(harness.query_by_label("Add to album").is_none());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    harness.get_by_label("3 chosen");
    press(&mut harness, "\u{2691}");
    let entries = harness.state().app.library.catalog.entries();
    assert!(entries.iter().all(|entry| entry.meta.flag == Flag::Picked));
    press(&mut harness, "Add to album");
    harness.get_all_by_label("Trip").last().expect("the album").click();
    harness.run();
    let albums = &harness.state().app.library.catalog.albums;
    assert_eq!(albums.albums_of(std::path::Path::new("b.jpg")), ["Trip"]);
    harness.get_all_by_label("\u{2716}").last().expect("in the bar").click();
    harness.run();
    assert!(harness.state().app.library.selected.is_empty());
}

#[test]
fn the_panels_come_and_go_with_their_keys() {
    let mut harness = focused_on_a();
    harness.key_press(Key::I);
    harness.key_press(Key::B);
    harness.run();
    let looks = harness.state().app.library.looks;
    assert_eq!((looks.info, looks.collections), (false, false));
    assert!(harness.query_by_label("Timeline").is_none());
    press(&mut harness, "\u{2630}");
    harness.key_press(Key::I);
    harness.run();
    assert_eq!(harness.state().app.library.looks, Looks::default());
}

#[test]
fn a_slash_goes_to_the_search_box() {
    let mut harness = harness(idle_app());
    harness.key_press(Key::Slash);
    harness.run();
    typed(&mut harness, "sea");
    assert_eq!(harness.state().app.library.query, "sea");
}

#[test]
fn the_first_screen_takes_the_pictures_folder_in_one_click() {
    let mut harness = harness(App { pictures: Some("/home/me/Pictures".into()), ..App::default() });
    harness.get_by_label("Use my Pictures folder").click();
    harness.run_steps(2);
    assert_eq!(harness.state().app.library.root, Some("/home/me/Pictures".into()));
}
