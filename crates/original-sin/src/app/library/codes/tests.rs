use super::*;
use crate::app::library::edit;
use crate::app::library::testing::library;

fn codes(kept: &str) -> Codes {
    Codes { kept: kept.into(), typing: None }
}

#[test]
fn codes_are_replaced_by_what_they_stand_for() {
    let codes = codes("ak Ada King\n  =bo=\tBo Peep  \n\nalone\n");
    assert_eq!(codes.expanded("=ak= and =bo= at =home="), "Ada King and Bo Peep at =home=");
    assert_eq!(codes.expanded("ak = 2"), "ak = 2");
}

#[test]
fn a_line_with_no_more_than_a_code_is_pointed_out() {
    let codes = Codes { typing: Some("ak Ada\n\nalone\nbo Bo".into()), ..Codes::default() };
    assert_eq!(codes.typed(), (2, Some("alone")));
}

#[test]
fn typed_codes_are_kept_once_saved_and_work_in_every_field() {
    let mut library = library(&["a.jpg"]);
    for msg in [Msg::Ask, Msg::Type("ak Ada King".into()), Msg::Cancel] {
        assert_eq!(library.code(msg), Vec::<Cmd>::new());
    }
    assert_eq!(library.codes, Codes::default());
    for msg in [Msg::Ask, Msg::Type("ak Ada King".into()), Msg::Confirm] {
        drop(library.code(msg));
    }
    for (field, text) in [
        (Field::Person, "=ak="),
        (Field::Caption, "{people}, {date}"),
        (Field::Tag, "Family/=ak="),
        (Field::Creator, "=ak="),
    ] {
        drop(library.edit(edit::Msg::Draft(field, text.into())));
        drop(library.edit(edit::Msg::Commit(field)));
    }
    let meta = &library.catalog.entries()[0].meta;
    assert_eq!(meta.caption.as_deref(), Some("Ada King, 1 March 2024"));
    assert_eq!(library.draft(Field::Caption), "Ada King, 1 March 2024");
    assert_eq!(meta.tags.iter().map(ToString::to_string).collect::<Vec<_>>(), ["Family/Ada King"]);
    assert_eq!(
        (meta.people[0].name.as_str(), meta.creator.as_deref()),
        ("Ada King", Some("Ada King"))
    );
}
