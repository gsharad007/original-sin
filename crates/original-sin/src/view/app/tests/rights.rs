//! The creator and copyright in the info panel, set from a saved template,
//! and what copies say about the photo, in the export settings.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::{a_meta, focused_on_a, hover_tool};
use crate::app::library::Field;
use crate::app::library::rights::{CopyDetails, Template};

#[test]
fn a_saved_template_sets_the_creator_and_copyright_and_can_be_forgotten() {
    let mut harness = focused_on_a();
    let (creator, copyright) = ("Ann".into(), "\u{a9} Acme".into());
    let template = Template { name: "Work".into(), creator, copyright, ..Template::default() };
    harness.state_mut().app.library.templates.push(template);
    harness.get_by_label("Rights").click();
    harness.run();
    harness.get_by_label("Work").click();
    harness.run();
    let meta = a_meta(&harness);
    assert_eq!(
        (meta.creator.as_deref(), meta.copyright.as_deref()),
        (Some("Ann"), Some("\u{a9} Acme"))
    );
    assert_eq!(harness.state().app.library.draft(Field::Creator), "Ann");
    harness.get_by_label("Forget Work").click();
    harness.run();
    assert_eq!(harness.state().app.library.templates, Vec::<Template>::new());
}

#[test]
fn copies_can_be_told_to_say_nothing_about_the_photo() {
    let mut harness = focused_on_a();
    hover_tool(&mut harness, "Export settings");
    harness.get_by_label(CopyDetails::Leave.label()).click();
    harness.run();
    assert_eq!(harness.state().app.library.copy_details, CopyDetails::Leave);
}

#[test]
fn short_codes_are_typed_a_line_each_and_kept() {
    let mut harness = focused_on_a();
    harness.get_by_label("Rights").click();
    harness.run();
    harness.get_by_label("Short codes\u{2026}").click();
    harness.run();
    let codes = harness.get_all_by_role(Role::MultilineTextInput).next_back();
    codes.expect("after the caption").type_text("ak Ada King");
    harness.run();
    harness.get_by_label("1 code");
    harness.get_by_label("Save").click();
    harness.run();
    let codes = &harness.state().app.library.codes;
    assert_eq!((codes.kept.as_str(), codes.typing.as_ref()), ("ak Ada King", None));
}
