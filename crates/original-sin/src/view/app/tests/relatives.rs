//! When someone was born and who their relatives are, and dates known only
//! roughly.

use super::*;
use crate::app::library::{edit, relatives};

/// The library with Ada's family typed into its dialog and saved.
fn related() -> Harness<'static, State> {
    let mut harness = focused_on_a();
    harness.state_mut().app.step(relatives::Msg::Ask("Ada".into()).into()).clear();
    harness.run();
    for (label, typed) in [("Born", "June 2017"), ("Children", "Bo, Cy")] {
        harness.get_by_label(label).focus();
        harness.run();
        harness.get_by_label(label).type_text(typed);
        harness.run();
    }
    harness
}

#[test]
fn someones_birthday_and_children_are_typed_and_their_age_is_shown() {
    let mut harness = related();
    harness.get_by_label("On no photo yet: Bo, Cy");
    harness.get_by_label("Save").click();
    harness.run();
    let relatives = harness.state().app.library.catalog.albums.relatives("Ada");
    assert_eq!((relatives.born.as_str(), relatives.children.as_str()), ("2017-06", "Bo, Cy"));
    harness.get_by_label_contains("Ada (");
}

#[test]
fn enter_saves_the_family_and_escape_leaves_it() {
    let mut harness = related();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().app.library.relating.is_none());
    let kept = harness.state().app.library.catalog.albums.relatives("Bo");
    assert_eq!(kept.parents, "Ada");
    harness.state_mut().app.step(relatives::Msg::Ask("Bo".into()).into()).clear();
    harness.run();
    harness.get_by_label("Brothers and sisters: Cy");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().app.library.relating.is_none());
}

#[test]
fn a_date_known_only_roughly_is_shown_as_it_was_said() {
    let mut harness = focused_on_a();
    let library = &mut harness.state_mut().app.library;
    let when = sin_catalog::when::said("1980s");
    drop(library.on(edit::Msg::Apply(sin_catalog::Edit::Taken(when)).into()));
    harness.run();
    assert_eq!(harness.state().app.library.overview.roughly.len(), 1);
    harness.get_by_label("1980s");
    harness.get_by_label("1980s   1");
}
