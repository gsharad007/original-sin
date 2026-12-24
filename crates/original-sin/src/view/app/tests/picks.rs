//! Taking in what people shown a web gallery send back.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use sin_catalog::Collection;
use sin_catalog::picks::Mark;

use super::{a_meta, focused_on_a};
use crate::app::library::picks;

#[test]
fn pasted_picks_are_told_before_they_are_taken_in() {
    let mut harness = focused_on_a();
    let library = &harness.state().app.library;
    let at = library.focus.expect("a photo");
    let mark = Mark::of(&library.catalog.entries()[at]);
    drop(harness.state_mut().app.step(picks::Msg::Ask.into()));
    harness.run();
    let field = harness.get_all_by_role(Role::MultilineTextInput).next_back();
    field.expect("the dialog's").type_text(&format!("0001 {mark} picked: Lovely"));
    harness.run();
    harness.get_by_label("1 photo for the album \u{201c}Picks\u{201d} \u{b7} 1 remarked on");
    harness.get_by_label("Save").click();
    harness.run();
    assert_eq!(harness.state().app.library.collection, Collection::Album("Picks".into()));
    assert_eq!(a_meta(&harness).note.as_deref(), Some("Lovely"));
}
