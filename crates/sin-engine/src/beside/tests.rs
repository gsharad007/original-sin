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
    assert_eq!(beside(&json, false), Some(Beside::Photo(found)));
}

#[test]
fn an_odd_value_says_nothing_but_loses_no_date() {
    let json = format!(r#"{{"title":"a.jpg",{TAKEN},"people":"Ann"}}"#);
    assert_eq!(told(&json), Told::default());
    assert!(crate::sidecar::parse(&json).taken.is_some());
}

/// The title of the album the file is about, by what it says alone.
fn album_of(json: &str) -> Option<String> {
    titled(json, false)
}

fn titled(json: &str, is_albums: bool) -> Option<String> {
    let Beside::Album(title) = beside(json, is_albums)? else { return None };
    Some(title)
}

#[test]
fn an_album_is_known_by_what_its_file_says() {
    let new = r#"{"title":" Paris ","description":"","access":"protected","date":{}}"#;
    assert_eq!(album_of(new).as_deref(), Some("Paris"));
    let old = r#"{"albumData":{"title":"Rome","date":{"timestamp":"1"}}}"#;
    assert_eq!(album_of(old).as_deref(), Some("Rome"));
}

#[test]
fn a_title_alone_is_an_albums_only_in_the_file_of_one() {
    let shared = r#"{"title":"Oslo ","sharedAlbumComments":[{"text":"hi"}]}"#;
    for json in [r#"{"title":"Oslo"}"#, r#"{"title":"Oslo","description":""}"#, shared] {
        assert_eq!(titled(json, true).as_deref(), Some("Oslo"), "{json}");
        assert_eq!(titled(json, false), None, "{json}");
    }
    for json in
        [r#"{"title":"App","version":2}"#, r#"{"title":""}"#, r#"{"sharedAlbumComments":[]}"#]
    {
        assert_eq!(titled(json, true), None, "{json}");
    }
    assert_eq!(titled(r#"{"title":"Photos from 2013"}"#, true), None);
}

#[test]
fn years_notes_and_nameless_albums_are_no_albums() {
    for title in ["Photos from 2024", "Fotos von 2019", "", "  "] {
        assert_eq!(album_of(&format!(r#"{{"title":"{title}","access":"x"}}"#)), None, "{title}");
    }
    let trip = album_of(r#"{"title":"Photos from 2024 trip","access":""}"#);
    assert_eq!(trip.map(|title| title.len()), Some(21));
    let note = r#"{"title":"Shopping","textContent":"milk"}"#;
    for other in [note, "[1, 2]", "not json"] {
        assert_eq!(beside(other, true), None);
    }
}
