//! Making a file again: the dialog from the Tools menu, and what it sends.

use eframe::egui::{Key, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::Original;
use sin_library::Told;
use sin_output::export::Format;
use sin_output::record;

use super::{State, idle_app, press, tool_opened};
use crate::app::Cmd;
use crate::app::library::Cmd as LibraryCmd;
use crate::app::library::remake::{Found, Msg};

fn opened() -> Harness<'static, State> {
    tool_opened(idle_app(), "Make again\u{2026}")
}

/// The dialog told that a copy was made of the library's first photo.
fn told() -> Harness<'static, State> {
    let mut harness = opened();
    let entry = &harness.state().app.library.catalog.entries()[0];
    let original = Original::whole(entry.path(), entry.facts.content);
    let how = (Format::Jpeg { quality: 90 }, Some(2048), None);
    let told = Ok(Some(Told { making: record::copy(original, how), said: None }));
    let found = Found { file: "/out/Rome.jpg".into(), told, music: None };
    for msg in [Msg::Choose, Msg::Read(Box::new(found))] {
        drop(harness.state_mut().app.step(msg.into()));
    }
    harness.run();
    harness
}

fn exports(harness: &Harness<'static, State>) -> usize {
    let sent = harness.state().sent.iter();
    sent.filter(|command| matches!(command, Cmd::Library(LibraryCmd::Export { .. }))).count()
}

fn places(harness: &Harness<'static, State>) -> [Rect; 3] {
    ["Yes, make it again", "Cancel", "Choose a file\u{2026}"]
        .map(|name| harness.get_by_label(name).rect())
}

#[test]
fn the_dialog_tells_what_will_be_made_and_makes_it_on_a_yes() {
    let mut harness = told();
    for words in ["Rome.jpg", "copy", "format JPEG, quality 90, longest side 2048", "/out"] {
        harness.get_by_label(words);
    }
    assert_eq!(exports(&harness), 0, "it asks first");
    press(&mut harness, "Yes, make it again");
    assert_eq!(exports(&harness), 1);
    assert!(harness.state().app.library.remaking.is_none());
}

#[test]
fn a_file_of_another_version_is_said_to_be_so() {
    let mut harness = told();
    let warning = "Original Sin 0.0.1 made it: this version may draw it a little otherwise.";
    assert!(harness.query_by_label_contains("made it: ").is_none());
    let remaking = harness.state_mut().app.library.remaking.as_mut();
    let told = remaking.and_then(|remaking| remaking.told.as_mut()).expect("read");
    told.making.app = "Original Sin 0.0.1".into();
    harness.run();
    harness.get_by_label_contains(warning);
}

#[test]
fn nothing_in_the_dialog_moves_once_the_file_is_read() {
    let (reading, read) = (opened(), told());
    assert_eq!(places(&reading), places(&read));
}

#[test]
fn enter_says_yes_only_when_there_is_something_to_make() {
    let mut harness = opened();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().app.library.remaking.is_some());
    press(&mut harness, "Choose a file\u{2026}");
    let asked = |c: &Cmd| matches!(c, Cmd::Library(LibraryCmd::PickMade(_)));
    assert!(harness.state().sent.iter().any(asked));
    press(&mut harness, "Cancel");
    assert!(harness.state().app.library.remaking.is_none());
    let mut harness = told();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(exports(&harness), 1);
}
