//! The creator and copyright in the info panel, set from a saved template,
//! and what copies say about the photo, in the export settings.

use egui_kittest::kittest::Queryable;

use super::{a_meta, focused_on_a};
use crate::app::library::Field;
use crate::app::library::rights::{CopyDetails, Template};

#[test]
fn a_saved_template_sets_the_creator_and_copyright_and_can_be_forgotten() {
    let mut harness = focused_on_a();
    let template =
        Template { name: "Work".into(), creator: "Ann".into(), copyright: "\u{a9} Acme".into() };
    harness.state_mut().app.library.templates.push(template);
    harness.get_by_label("Creator and copyright").click();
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
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Export settings").hover();
    harness.run();
    harness.get_by_label(CopyDetails::Leave.label()).click();
    harness.run();
    assert_eq!(harness.state().app.library.copy_details, CopyDetails::Leave);
}
