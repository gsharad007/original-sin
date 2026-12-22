//! The keys that go straight to a thing, in the grid, on the map and in
//! the finder, and the sheet that lists them.

use super::reach::strike;
use super::*;
use crate::app::library::{About, Kit, Section, looks};

fn words(harness: &mut Harness<'static, State>, words: &str) {
    harness.event(egui::Event::Text(words.into()));
    harness.run();
}

#[test]
fn a_letter_goes_to_each_field_and_esc_only_leaves_it() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::T]);
    words(&mut harness, "grand");
    strike(&mut harness, &[Key::Enter]);
    assert!(a_meta(&harness).tags.iter().any(|tag| tag.as_str() == "grand"));
    strike(&mut harness, &[Key::A]);
    words(&mut harness, "New");
    strike(&mut harness, &[Key::Enter]);
    assert!(harness.state().app.library.catalog.albums.names().any(|name| name == "New"));
    strike(&mut harness, &[Key::W]);
    words(&mut harness, "Bob");
    strike(&mut harness, &[Key::Enter, Key::Enter, Key::E, Key::D]);
    words(&mut harness, "!");
    strike(&mut harness, &[Key::Escape]);
    assert!(a_meta(&harness).caption.is_some_and(|caption| caption.contains('!')));
    assert!(harness.state().app.library.viewer.is_some(), "Esc left the field, not the photo");
    assert!(a_meta(&harness).people.iter().any(|face| face.name == "Bob"));
    strike(&mut harness, &[Key::Escape]);
    assert!(harness.state().app.library.viewer.is_none());
}

#[test]
fn photos_apart_are_chosen_one_by_one() {
    let mut harness = harness(idle_app());
    strike(&mut harness, &[Key::Home]);
    let first = harness.state().app.library.focus;
    harness.key_press(Key::End);
    harness.run();
    let last = harness.state().app.library.focus.expect("last");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowLeft);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.focus == first && library.selected == [last].into());
    strike(&mut harness, &[Key::Space]);
    assert_eq!(harness.state().app.library.selected.len(), 2);
    strike(&mut harness, &[Key::Space]);
    assert_eq!(harness.state().app.library.selected, [last].into());
}

#[test]
fn the_grid_and_its_panels_have_direct_keys() {
    let mut harness = focused_on_a();
    let size = harness.state().app.library.thumb_size;
    strike(&mut harness, &[Key::Plus, Key::V, Key::H, Key::CloseBracket]);
    let library = &harness.state().app.library;
    assert!(library.thumb_size > size && library.highlights.is_some());
    assert_eq!(library.looks.about, About::Camera);
    assert_eq!(a_meta(&harness).label, Some(Label::Purple));
    strike(&mut harness, &[Key::OpenBracket, Key::OpenBracket, Key::Minus, Key::H, Key::U]);
    assert_eq!(harness.state().app.library.looks.about, About::Rights);
    strike(&mut harness, &[Key::S]);
    assert!(harness.state().app.library.sorting.is_some());
}

#[test]
fn control_and_a_number_go_to_a_tab() {
    let mut harness = harness(idle_app());
    for (key, tab) in [(Key::Num3, Tab::Map), (Key::Num2, Tab::Import), (Key::Num1, Tab::Library)] {
        harness.key_press_modifiers(Modifiers::COMMAND, key);
        harness.run();
        assert_eq!(harness.state().app.tab, tab);
    }
}

#[test]
fn the_map_is_moved_and_photos_placed_and_shown() {
    let mut app = idle_app();
    app.tab = Tab::Map;
    let mut harness = harness(app);
    harness.run();
    let before = harness.state().app.map.view;
    strike(&mut harness, &[Key::ArrowRight, Key::ArrowUp, Key::Plus]);
    let view = harness.state().app.map.view;
    assert!(view.longitude > before.longitude && view.latitude > before.latitude);
    assert!(view.zoom > before.zoom);
    strike(&mut harness, &[Key::End]);
    press(&mut harness, "Place 1 photo in the middle");
    let library = &harness.state().app.library;
    let placed = library.current().and_then(|at| library.catalog.get(at)?.place()).expect("placed");
    assert!((placed.longitude() - view.longitude).abs() < 0.01);
    strike(&mut harness, &[Key::Num0, Key::Enter]);
    assert_eq!(harness.state().app.tab, Tab::Library);
    assert!(matches!(harness.state().app.library.collection, Collection::Paths(_)));
}

#[test]
fn the_finder_takes_up_tools_and_marks() {
    let mut harness = focused_on_a();
    let find = |harness: &mut Harness<'static, State>, what: &str| {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
        harness.run();
        words(harness, what);
        strike(harness, &[Key::Enter]);
    };
    find(&mut harness, "purple");
    assert_eq!(a_meta(&harness).label, Some(Label::Purple));
    find(&mut harness, "sepia");
    find(&mut harness, "change a round");
    let library = &harness.state().app.library;
    assert_eq!(library.retouch.brush, Some(crate::app::library::retouch::Brush::Radial));
    assert_eq!(library.looks.kit, Kit::Areas);
    find(&mut harness, "info: place");
    let library = &harness.state().app.library;
    assert!(!library.retouch.open && library.looks.about == About::Place);
    drop(harness.state_mut().app.step(looks::Msg::Collections.into()));
    find(&mut harness, "list: albums");
    let looks = harness.state().app.library.looks;
    assert!(looks.collections && looks.section == Section::Albums);
}

#[test]
fn every_key_is_on_the_sheet() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::F1]);
    harness.get_by_label("Letters to type for a click");
    let sheet = harness.get_by_label("Apply the crop").rect();
    assert!(harness.ctx.content_rect().contains_rect(sheet));
    strike(&mut harness, &[Key::P, Key::Escape]);
    assert!(!harness.state().app.keys);
    let library = &harness.state().app.library;
    let keys = crate::view::library::actions::all().map(|action| action.keys);
    let more = crate::view::library::doable::all(library).into_iter().map(|does| does.keys);
    for key in keys.chain(more).filter(|key| !key.is_empty()) {
        let star = matches!(key, "1" | "2" | "3" | "4" | "5");
        assert!(star || crate::view::sheet::lists(key), "{key} is not on the sheet");
    }
}
