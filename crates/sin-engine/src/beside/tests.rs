use super::*;

const TAKEN: &str = r#""photoTakenTime":{"timestamp":"1710000000"}"#;

#[test]
fn people_and_favourites_are_read() {
    let json = format!(
        r#"{{"title":"a.jpg",{TAKEN},"favorited":true,
            "people":[{{"name":"Ann"}},{{"name":" Bo "}},{{"name":""}},{{}}]}}"#
    );
    let found = told(&json);
    assert!(found.extras.favorite && found.extras.albums.is_empty());
    assert_eq!(found.extras.people.iter().collect::<Vec<_>>(), ["Ann", "Bo"]);
    assert_eq!(found.shot, Some(("a.jpg".into(), UtcSecond::from_unix(1_710_000_000))));
    assert_eq!(beside(&json), Some(Beside::Photo(found)));
}

#[test]
fn an_odd_value_says_nothing_but_loses_no_date() {
    let json = format!(r#"{{"title":"a.jpg",{TAKEN},"people":"Ann"}}"#);
    assert_eq!(told(&json), Told::default());
    assert!(crate::sidecar::parse(&json).taken.is_some());
}

#[test]
fn an_album_is_known_by_what_its_file_says_not_by_its_name() {
    let new = r#"{"title":" Paris ","description":"","access":"protected","date":{}}"#;
    assert_eq!(album(new).as_deref(), Some("Paris"));
    let old = r#"{"albumData":{"title":"Rome","date":{"timestamp":"1"}}}"#;
    assert_eq!(album(old).as_deref(), Some("Rome"));
}

#[test]
fn years_notes_and_nameless_albums_are_no_albums() {
    for title in ["Photos from 2024", "Fotos von 2019", "", "  "] {
        assert_eq!(album(&format!(r#"{{"title":"{title}","access":"x"}}"#)), None, "{title}");
    }
    assert_eq!(
        album(r#"{"title":"Photos from 2024 trip","access":""}"#).map(|t| t.len()),
        Some(21)
    );
    let note = r#"{"title":"Shopping","textContent":"milk"}"#;
    assert_eq!(beside(note), None);
    assert_eq!(beside("[1, 2]"), None);
    assert_eq!(beside("not json"), None);
}
