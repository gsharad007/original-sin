use sin_catalog::{Edit, xmp};
use sin_core::Place;

use super::*;
use crate::app::library::edit;
use crate::app::library::testing::library;

fn typed(library: &mut Library, field: Field, text: &str) -> Vec<Cmd> {
    drop(library.edit(edit::Msg::Draft(field, text.into())));
    library.edit(edit::Msg::Commit(field))
}

fn rights_of(library: &Library, at: usize) -> (Option<String>, Option<String>) {
    let meta = &library.catalog.entries()[at].meta;
    (meta.creator.clone(), meta.copyright.clone())
}

fn template(name: &str, creator: &str, copyright: &str) -> Template {
    Template { name: name.into(), creator: creator.into(), copyright: copyright.into() }
}

#[test]
fn a_typed_creator_and_copyright_land_on_the_chosen_photos() {
    let mut library = library(&["a.jpg", "b.jpg"]);
    library.selected = [0, 1].into();
    assert!(matches!(&typed(&mut library, Field::Creator, " Ann Lee ")[..], [Cmd::Write { .. }]));
    drop(typed(&mut library, Field::Copyright, "\u{a9} 2026 Ann Lee"));
    let both = (Some("Ann Lee".to_owned()), Some("\u{a9} 2026 Ann Lee".to_owned()));
    assert_eq!((rights_of(&library, 0), rights_of(&library, 1)), (both.clone(), both));
    drop(typed(&mut library, Field::Creator, ""));
    assert_eq!(rights_of(&library, 1).0, None);
    library.selected.clear();
    library.focus = Some(0);
    library.sync_drafts();
    assert_eq!(
        (library.draft(Field::Creator), library.draft(Field::Copyright)),
        ("", "\u{a9} 2026 Ann Lee")
    );
}

#[test]
fn a_template_sets_both_at_once_and_one_undo_takes_both_back() {
    let mut library = library(&["a.jpg"]);
    drop(library.edit(edit::Msg::Draft(Field::Creator, "Ann".into())));
    drop(library.edit(edit::Msg::Draft(Field::Copyright, "\u{a9} Ann".into())));
    assert_eq!(typed(&mut library, Field::RightsName, "Mine"), Vec::<Cmd>::new());
    assert_eq!(library.templates, [template("Mine", "Ann", "\u{a9} Ann")]);
    assert_eq!(library.draft(Field::RightsName), "");
    assert_eq!(rights_of(&library, 0), (None, None), "saving sets nothing");
    library.draft_mut(Field::Creator).clear();
    let commands = library.rights(Msg::Use("Mine".into()));
    assert!(matches!(&commands[..], [Cmd::Write { items, .. }] if items.len() == 1));
    assert_eq!(rights_of(&library, 0), (Some("Ann".into()), Some("\u{a9} Ann".into())));
    assert_eq!(library.draft(Field::Creator), "Ann");
    drop(library.edit(edit::Msg::Undo));
    assert_eq!(rights_of(&library, 0), (None, None));
    assert_eq!(library.rights(Msg::Use("Nobody".into())), Vec::<Cmd>::new());
}

#[test]
fn templates_are_kept_by_name_and_need_something_in_them() {
    let mut library = library(&["a.jpg"]);
    *library.draft_mut(Field::Copyright) = "\u{a9} Acme".into();
    drop(typed(&mut library, Field::RightsName, "work"));
    *library.draft_mut(Field::Copyright) = "\u{a9} Acme Ltd".into();
    drop(typed(&mut library, Field::RightsName, "work"));
    *library.draft_mut(Field::Creator) = "Bo".into();
    drop(typed(&mut library, Field::RightsName, "Home"));
    assert_eq!(
        library.templates,
        [template("Home", "Bo", "\u{a9} Acme Ltd"), template("work", "", "\u{a9} Acme Ltd")]
    );
    drop(library.rights(Msg::Forget("work".into())));
    assert_eq!(library.templates.len(), 1);
    library.draft_mut(Field::Creator).clear();
    library.draft_mut(Field::Copyright).clear();
    drop(typed(&mut library, Field::RightsName, "Empty"));
    assert!(library.notice.is_some() && library.templates.len() == 1);
    assert_eq!(library.draft(Field::RightsName), "Empty", "kept to try again");
}

#[test]
fn templates_and_what_copies_carry_stay_when_another_library_opens() {
    let mut library = library(&["a.jpg"]);
    library.templates.push(template("Work", "Ann", "\u{a9} Acme"));
    library.copy_details = CopyDetails::WithPlace;
    drop(library.on(crate::app::library::load::Msg::Open("/other".into()).into()));
    assert_eq!((library.templates.len(), library.copy_details), (1, CopyDetails::WithPlace));
}

#[test]
fn copies_carry_the_details_the_setting_allows() {
    let mut library = library(&["a.jpg"]);
    let place = Place::try_new(48.85, 2.35, None).expect("a place");
    drop(library.edit(edit::Msg::Apply(Edit::Place(Some(place)))));
    drop(library.edit(edit::Msg::Apply(Edit::Creator(Some("Ann".into())))));
    let carried = |library: &Library| {
        let items = library.export_items(&[0]);
        items[0].xmp.as_deref().map(xmp::read)
    };
    let without = carried(&library).expect("details");
    assert_eq!((without.creator.as_deref(), without.place), (Some("Ann"), None));
    drop(library.rights(Msg::CopyDetails(CopyDetails::WithPlace)));
    assert!(carried(&library).expect("details").place.is_some());
    drop(library.rights(Msg::CopyDetails(CopyDetails::Leave)));
    assert_eq!(carried(&library), None);
    let labels: std::collections::BTreeSet<_> =
        CopyDetails::ALL.into_iter().map(CopyDetails::label).collect();
    assert_eq!(labels.len(), 3);
    assert!(CopyDetails::ALL.into_iter().all(|d| CopyDetails::from_key(d.key()) == d));
}
