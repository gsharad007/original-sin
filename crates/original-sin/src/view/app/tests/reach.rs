//! Letters on every control, and what typing them does.

use std::collections::BTreeSet;

use super::*;
use crate::app::library::{Kit, Section};
use crate::view::reach::{letters, letters_at};

const ROLES: [Role; 9] = [
    Role::Button,
    Role::CheckBox,
    Role::RadioButton,
    Role::Slider,
    Role::SpinButton,
    Role::TextInput,
    Role::MultilineTextInput,
    Role::ComboBox,
    Role::Link,
];

/// Photos are gone to with the arrow keys, not with letters.
fn is_photo(label: &str) -> bool {
    [".jpg", ".mp4"].iter().any(|end| label.ends_with(end))
}

/// The controls on screen that can be used now and have no letters.
fn without_letters(harness: &Harness<'static, State>) -> Vec<String> {
    let window = harness.ctx.content_rect();
    let nodes = harness.query_all_by(|node| {
        let photo = node.label().is_some_and(|label| is_photo(&label));
        ROLES.contains(&node.role()) && !node.is_disabled() && !photo
    });
    let foot = harness.query_by_label("Hold to see the original").map(|foot| foot.rect().top());
    // WHY: sliders are cut off where their pane ends, so their middles are not on show
    let scrolled = |space: egui::Rect, what: &str| {
        let slides = ["Slider", "SpinButton"].iter().any(|role| what.contains(role));
        slides && foot.is_some_and(|foot| space.bottom() > foot - 12.0)
    };
    let named = |node: egui_kittest::Node<'_>| {
        let what = format!("{node:?}");
        (node.rect(), what.split(", focused").next().unwrap_or_default().to_owned())
    };
    let shown = nodes.map(named).filter(|(space, what)| !scrolled(*space, what));
    let shown = shown.filter(|(space, _)| space.is_positive() && window.contains(space.center()));
    let bare = shown.filter(|(space, _)| letters_at(&harness.ctx, space.center()).is_none());
    bare.map(|(_, what)| what).collect()
}

/// Shows the letters, and sees that all there is to use has its own.
pub(super) fn all_lettered(harness: &mut Harness<'static, State>, where_: &str) {
    lettered_but(harness, &[], where_);
}

/// The same of a menu or dialog, once `open` has opened it.
pub(super) fn lettered_over(
    harness: &mut Harness<'static, State>,
    open: impl FnOnce(&mut Harness<'static, State>),
    where_: &str,
) {
    let under = without_letters(harness);
    open(harness);
    lettered_but(harness, &under, where_);
}

/// The same, while a menu or dialog lies over the controls `under` it.
fn lettered_but(harness: &mut Harness<'static, State>, under: &[String], where_: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Semicolon);
    harness.run();
    let named = letters(&harness.ctx);
    assert!(!named.is_empty(), "no letters {where_}");
    assert_eq!(named.iter().collect::<BTreeSet<_>>().len(), named.len(), "twice {where_}");
    for name in &named {
        let begins = |other: &&String| *other != name && other.starts_with(name.as_str());
        assert_eq!(named.iter().find(begins), None, "{name} cannot be told apart {where_}");
    }
    let mut bare = without_letters(harness);
    bare.retain(|what| !under.contains(what));
    assert_eq!(bare, [""; 0], "without letters {where_}");
    harness.key_press(Key::Escape);
    harness.run();
}

/// Types letters or keys one after another.
pub(super) fn strike(harness: &mut Harness<'static, State>, keys: &[Key]) {
    for key in keys {
        harness.key_press(*key);
        harness.run();
    }
}

/// Shows the letters and types those of the control with this label.
fn reach_for(harness: &mut Harness<'static, State>, label: &str, modifiers: Modifiers) {
    if letters(&harness.ctx).is_empty() {
        harness.key_press(Key::Semicolon);
        harness.run();
    }
    let at = harness.get_by_label(label).rect().center();
    let name = letters_at(&harness.ctx, at).expect(label);
    for letter in name.to_uppercase().chars() {
        harness.key_press_modifiers(modifiers, Key::from_name(&letter.to_string()).expect("key"));
        harness.run();
    }
}

#[test]
fn everything_on_every_page_has_letters_of_its_own() {
    let mut harness = harness(library_app());
    for section in Section::ALL {
        harness.state_mut().app.library.looks.section = *section;
        harness.run();
        all_lettered(&mut harness, section.name());
    }
    for tab in [Tab::Map, Tab::Import] {
        drop(harness.state_mut().app.step(Msg::Tab(tab)));
        harness.run();
        all_lettered(&mut harness, tab_name(tab));
    }
    let mut harness = retouch::editing_a();
    for kit in Kit::ALL {
        harness.state_mut().app.library.looks.kit = *kit;
        harness.run();
        all_lettered(&mut harness, kit.name());
    }
    all_lettered(&mut self::harness(App::default()), "on the first screen");
}

#[test]
fn everything_in_menus_and_dialogs_has_letters_too() {
    for menu in ["Tools", "View", "Add to album", "Tag", "Share", "Make"] {
        let mut harness = focused_on_a();
        lettered_over(&mut harness, |harness| press(harness, menu), menu);
    }
    for key in [Key::F2, Key::Delete] {
        let mut harness = focused_on_a();
        lettered_over(&mut harness, |harness| strike(harness, &[key]), key.name());
    }
}

/// The letters of each of these controls.
fn names(harness: &mut Harness<'static, State>, labels: &[&str]) -> Vec<Option<String>> {
    strike(harness, &[Key::Semicolon]);
    let at = |label: &&str| harness.get_by_label(label).rect().center();
    let names = labels.iter().map(at).map(|at| letters_at(&harness.ctx, at)).collect();
    strike(harness, &[Key::Escape]);
    names
}

#[test]
fn letters_stay_the_same_whatever_is_shown() {
    let fixed = ["Tools", "Info", "Edit", "Untagged   2", "Timeline", "Tag", "Make", "Rights"];
    let mut harness = focused_on_a();
    let before = names(&mut harness, &fixed);
    assert!(before.iter().all(Option::is_some));
    harness.get_by_role_and_label(Role::Button, "c.mp4").click();
    harness.run();
    assert_eq!(names(&mut harness, &fixed), before, "on a photo with no tags or people");
    strike(&mut harness, &[Key::Enter]);
    assert_eq!(names(&mut harness, &["Tools", "Timeline", "Tag", "Rights"])[0], before[0]);
    let mut harness = retouch::editing_a();
    let foot = ["Fix", "Presets", "Make virtual copy"];
    let before = names(&mut harness, &foot);
    press(&mut harness, "Hues");
    assert_eq!(names(&mut harness, &foot), before, "on another tab of edits");
}

#[test]
fn typing_letters_clicks_and_goes_on_into_menus() {
    let mut harness = focused_on_a();
    reach_for(&mut harness, "Folders", Modifiers::NONE);
    assert_eq!(harness.state().app.library.looks.section, Section::Folders);
    assert!(letters(&harness.ctx).is_empty(), "done with after a click");
    reach_for(&mut harness, "Tools", Modifiers::NONE);
    assert!(!letters(&harness.ctx).is_empty(), "the menu's own letters follow");
    reach_for(&mut harness, "Find", Modifiers::NONE);
    reach_for(&mut harness, "Find copies and look-alikes", Modifiers::NONE);
    assert!(harness.state().app.library.tasks.is_running(Kind::LookAlikes));
}

#[test]
fn shift_right_clicks() {
    let mut harness = harness(idle_app());
    press(&mut harness, "Albums");
    reach_for(&mut harness, "Trip   1", Modifiers::SHIFT);
    reach_for(&mut harness, "Delete album", Modifiers::NONE);
    assert_eq!(harness.state().app.library.catalog.albums.names().count(), 0);
}

#[test]
fn letters_give_way_to_other_keys_and_the_pointer() {
    let mut harness = focused_on_a();
    strike(&mut harness, &[Key::Semicolon, Key::Escape]);
    assert_eq!(letters(&harness.ctx), [""; 0]);
    assert_eq!(harness.state().app.library.selected.len(), 1, "Esc only hid them");
    strike(&mut harness, &[Key::Semicolon]);
    press(&mut harness, "Folders");
    assert_eq!(letters(&harness.ctx), [""; 0]);
    strike(&mut harness, &[Key::Semicolon, Key::Enter]);
    assert!(harness.state().app.library.viewer.is_some(), "Enter did what it does");
}
