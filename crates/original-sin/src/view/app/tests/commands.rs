//! Going from panel to panel, sequences of keys, changing keys, and quick
//! work on one photo after another.

use egui_kittest::kittest::NodeT as _;

use super::reach::strike;
use super::*;
use crate::app::library::Section;

pub(super) fn with(harness: &mut Harness<'static, State>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

pub(super) fn words(harness: &mut Harness<'static, State>, words: &str) {
    harness.event(egui::Event::Text(words.into()));
    harness.run();
}

/// The label of what has the keys; none while the photos have them.
fn focused(harness: &Harness<'static, State>) -> Option<String> {
    let there = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
        node.is_focused() && node.role() != Role::Window
    };
    let node = harness.query_all_by(there).next()?;
    let node = node.accesskit_node();
    Some(node.label().unwrap_or_else(|| format!("{:?}", node.role())))
}

fn stars(harness: &Harness<'static, State>) -> Vec<u8> {
    let library = &harness.state().app.library;
    let photo = |&at: &usize| library.catalog.get(at).expect("photo").meta.rating.stars();
    library.shown.iter().map(photo).collect()
}

#[test]
fn tab_goes_round_the_panels_and_the_arrows_about_in_one() {
    let mut harness = focused_on_a();
    assert_eq!(focused(&harness), None);
    let mut seen = Vec::new();
    for _ in 0..12 {
        strike(&mut harness, &[Key::Tab]);
        seen.push(focused(&harness));
        if seen.last() == Some(&None) {
            break;
        }
    }
    assert!(seen.len() > 4 && seen.last() == Some(&None), "{seen:?}");
    with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(focused(&harness), seen[seen.len() - 2], "the same way back");
    strike(&mut harness, &[Key::Escape]);
    assert_eq!(focused(&harness), None);
    assert_eq!(harness.state().app.library.selected.len(), 1, "Esc left the panel only");
    strike(&mut harness, &[Key::Tab, Key::Tab, Key::ArrowDown, Key::ArrowDown, Key::Enter]);
    assert_eq!(harness.state().app.library.collection, Collection::Picked);
    strike(&mut harness, &[Key::ArrowUp, Key::Enter]);
    assert_eq!(harness.state().app.library.collection, Collection::Favorites);
}

#[test]
fn a_panel_keeps_the_keys_when_the_window_changes_size() {
    let mut harness = focused_on_a();
    let mut strike_tab = |size: egui::Vec2| {
        harness.set_size(size);
        harness.run();
        strike(&mut harness, &[Key::Tab]);
        focused(&harness)
    };
    let (wide, narrow) = (egui::vec2(1280.0, 860.0), egui::vec2(1240.0, 800.0));
    let resized = [wide, narrow, wide].map(&mut strike_tab);
    strike(&mut harness, &[Key::Escape]);
    for (key, there) in [Key::Tab, Key::F6, Key::Tab].into_iter().zip(&resized) {
        strike(&mut harness, &[key]);
        assert_eq!(&focused(&harness), there);
    }
    with(&mut harness, Modifiers::SHIFT, Key::F6);
    assert_eq!(focused(&harness), resized[1]);
}

#[test]
fn every_thing_in_a_panel_can_be_gone_to_with_arrows() {
    let mut harness = retouch::editing_a();
    strike(&mut harness, &[Key::Tab]);
    strike(&mut harness, &[Key::ArrowRight, Key::ArrowRight]);
    assert_eq!(focused(&harness).as_deref(), Some("Hues"));
    strike(&mut harness, &[Key::ArrowLeft]);
    let mut seen = std::collections::BTreeSet::new();
    for way in [Key::ArrowDown, Key::ArrowUp] {
        for _ in 0..30 {
            seen.extend(focused(&harness));
            strike(&mut harness, &[way]);
        }
    }
    for label in ["Exposure", "White point", "Make virtual copy"] {
        assert!(seen.iter().any(|there| there == label), "{label} not in {seen:?}");
    }
}

#[test]
fn a_sequence_goes_to_a_list_and_into_it() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::G]);
    assert_eq!(harness.state().app.library.looks.section, Section::Timeline);
    strike(&mut harness, &[Key::A]);
    assert_eq!(harness.state().app.library.looks.section, Section::Albums);
    assert_eq!(focused(&harness).as_deref(), Some("Trip   1"));
    strike(&mut harness, &[Key::Enter]);
    assert_eq!(harness.state().app.library.collection, Collection::Album("Trip".into()));
    strike(&mut harness, &[Key::Escape, Key::G, Key::G]);
    assert_eq!(harness.state().app.library.collection, Collection::All);
    strike(&mut harness, &[Key::G, Key::Escape, Key::B]);
    assert!(!harness.state().app.library.looks.collections, "Esc ended the sequence");
    strike(&mut harness, &[Key::G, Key::X]);
    assert_eq!(a_meta(&harness).flag, Flag::Picked, "nothing follows so");
}

#[test]
fn tools_are_taken_up_by_a_sequence() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::Q, Key::H]);
    let retouch = &harness.state().app.library.retouch;
    assert_eq!(retouch.brush, Some(crate::app::library::retouch::Brush::Heal));
    strike(&mut harness, &[Key::Escape]);
    assert!(harness.state().app.library.retouch.brush.is_none());
    assert!(harness.state().app.library.viewer.is_some());
    strike(&mut harness, &[Key::E, Key::Escape]);
    assert!(harness.state().app.library.viewer.is_none());
}

#[test]
fn shift_marks_and_goes_on_and_a_dot_does_it_again() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::Home]);
    with(&mut harness, Modifiers::SHIFT, Key::Num2);
    with(&mut harness, Modifiers::SHIFT, Key::Period);
    assert_eq!(stars(&harness), [2, 4, 2], "the one between is only passed");
}

#[test]
fn going_on_after_marking_can_be_switched_on() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::Home, Key::Enter]);
    with(&mut harness, Modifiers::COMMAND, Key::M);
    strike(&mut harness, &[Key::Num1, Key::Num2, Key::Num3, Key::Num5]);
    assert_eq!(stars(&harness), [1, 2, 5], "it stays at the last");
    with(&mut harness, Modifiers::COMMAND, Key::M);
    strike(&mut harness, &[Key::Home, Key::Num2, Key::Num3]);
    assert_eq!(stars(&harness), [3, 2, 5]);
}

#[test]
fn a_held_key_and_the_arrows_change_an_edit_in_one_step() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::Enter]);
    harness.key_down(Key::J);
    harness.step();
    for _ in 0..3 {
        harness.key_press(Key::ArrowUp);
        harness.step();
    }
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.step();
    assert_eq!(a_meta(&harness).develop.exposure, 0, "shown, not kept yet");
    let draft = harness.state().app.library.retouch.draft.clone().expect("shown");
    assert_eq!(draft.exposure, 13);
    harness.key_up(Key::J);
    harness.run();
    assert_eq!(a_meta(&harness).develop.exposure, 13);
    with(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(a_meta(&harness).develop.exposure, 0);
}

#[test]
fn enter_on_a_slider_takes_its_number_and_comes_back() {
    let mut harness = retouch::editing_a();
    strike(&mut harness, &[Key::ArrowDown; 4]);
    assert_eq!(focused(&harness).as_deref(), Some("Exposure"));
    strike(&mut harness, &[Key::Enter]);
    words(&mut harness, "35");
    strike(&mut harness, &[Key::Enter]);
    assert_eq!(a_meta(&harness).develop.exposure, 35);
    assert_eq!(focused(&harness).as_deref(), Some("Exposure"));
    with(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(a_meta(&harness).develop.exposure, 0, "in one step");
}

#[test]
fn first_screens_are_gone_about_with_arrows() {
    let mut harness = harness(App { tab: Tab::Import, ..App::default() });
    harness.run();
    strike(&mut harness, &[Key::ArrowDown]);
    let first = focused(&harness);
    strike(&mut harness, &[Key::ArrowDown]);
    assert!(first.is_some() && focused(&harness) != first);
}
