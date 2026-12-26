use sin_catalog::{Collection, Edit, Face};
use time::{Date, Month};

use super::*;
use crate::app::library::testing::library;
use crate::app::library::{Field, browse, edit};

/// Five photos of March 2024 looked at on Boxing Day, two of Ada.
fn asked(text: &str) -> Library {
    let mut library = library(&["a.jpg", "b.jpg", "beach.jpg", "d.mp4", "e.jpg"]);
    library.today = Date::from_calendar_date(2024, Month::December, 26).expect("a day");
    let ada = Face { name: "Ada King".into(), area: None };
    drop(library.catalog.apply(&[0, 3], &Edit::AddPerson(ada)));
    library.recount();
    drop(library.on(browse::Msg::Search(text.into()).into()));
    library
}

fn answer(library: &Library) -> Option<&str> {
    library.asked.as_ref()?.answer.as_deref()
}

#[test]
fn a_question_finds_its_photos_and_is_answered() {
    let library = asked("how many photos of Ada this year?");
    assert_eq!((library.shown.len(), answer(&library)), (2, Some("1 photo and 1 video")));
    assert_eq!(library.search_text(), "@\"ada king\" date:2024-01-01..2024-12-31");
    let library = asked("photos of ada last year");
    assert_eq!((library.shown.len(), answer(&library)), (0, None));
}

#[test]
fn words_are_looked_for_as_typed_and_only_then_read_loosely() {
    for (text, count, search) in [
        ("beach", 1, None),
        ("ada spring 2024", 2, Some("@\"ada king\" date:2024-03-01..2024-05-31")),
        ("nothing 2024", 0, None),
    ] {
        let library = asked(text);
        let read = library.asked.as_ref().map(|asked| asked.question.search.as_str());
        assert_eq!((library.shown.len(), read), (count, search), "{text}");
    }
}

#[test]
fn a_question_saved_by_name_finds_the_same_photos() {
    let mut library = asked("photos of Ada this year");
    let steps: [super::super::Msg; 4] = [
        edit::Msg::Draft(Field::SearchName, "Hers".into()).into(),
        edit::Msg::Commit(Field::SearchName).into(),
        browse::Msg::Search(String::new()).into(),
        browse::Msg::Show(Collection::Search("Hers".into())).into(),
    ];
    for step in steps {
        drop(library.on(step));
    }
    assert_eq!(library.shown.len(), 2);
}
