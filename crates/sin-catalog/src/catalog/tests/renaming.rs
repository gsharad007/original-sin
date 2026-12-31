use super::*;
use crate::meta::{Area, Tag};

fn tag(name: &str) -> Tag {
    Tag::parse(name).expect("tag")
}

fn face(name: &str, area: Option<Area>) -> Face {
    Face { name: name.into(), area }
}

fn area() -> Option<Area> {
    Area::from_fractions(0.5, 0.5, 0.1, 0.1)
}

#[test]
fn a_keyword_takes_those_within_it_along_and_joins_one_already_there() {
    let tags = BTreeSet::from(["Sea/North", "Seat", "Ocean/North"].map(tag));
    let entries = vec![
        entry("a.jpg", None, Meta { tags, ..Meta::default() }),
        entry("b.jpg", None, Meta::default()),
    ];
    let mut catalog = Catalog::new(entries, Albums::default());
    let changed = catalog.rename_keyword(&tag("Sea"), &tag("Ocean"));
    assert_eq!(changed.iter().map(|(at, was)| (*at, was.tags.len())).collect::<Vec<_>>(), [(0, 3)]);
    let now = &catalog.get(0).expect("photo").meta.tags;
    assert_eq!(*now, BTreeSet::from(["Ocean/North", "Seat"].map(tag)));
    assert_eq!(catalog.rename_keyword(&tag("Sea"), &tag("Ocean")).len(), 0, "nothing left to do");
}

#[test]
fn a_person_renamed_to_someone_there_is_named_once_and_keeps_their_faces() {
    let cases = [
        (vec![face("Ann", area()), face("Anna", None)], vec![face("Anna", area())]),
        (vec![face("Ann", None), face("Anna", None)], vec![face("Anna", None)]),
        (vec![face("Ann", None), face("Bo", None)], vec![face("Anna", None), face("Bo", None)]),
    ];
    for (people, expected) in cases {
        let meta = Meta { people, ..Meta::default() };
        let mut catalog = Catalog::new(vec![entry("a.jpg", None, meta)], Albums::default());
        assert_eq!(catalog.rename_person("Ann", "Anna").len(), 1);
        let mut now = catalog.get(0).expect("photo").meta.people.clone();
        now.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(now, expected);
    }
    assert_eq!(catalog().rename_person("Ada", "Ada L.").len(), 1, "alone on a photo");
}

/// An outer album shows the photos of those within it, virtual copies too.
#[test]
fn an_album_shows_what_is_in_the_albums_within_it() {
    let mut albums = Albums::default();
    albums.add("Trips/Rome", [Path::new("a.jpg")]);
    albums.add("Trips/Oslo", [Path::new("b.jpg"), Path::new("a.jpg")]);
    let entries = ["a.jpg", "b.jpg", "c.jpg"].map(|name| entry(name, None, Meta::default()));
    let mut catalog = Catalog::new(entries.to_vec(), albums);
    assert_eq!(pick_from(&catalog, &Collection::Album("Trips".into())), ["b.jpg", "a.jpg"]);
    assert_eq!(catalog.overview().albums[0], ("Trips".to_owned(), 2));
    assert_eq!(catalog.add_copy(0), Some(3));
    assert_eq!(
        pick_from(&catalog, &Collection::Album("Trips/Rome".into())),
        ["a.jpg (copy 1)", "a.jpg"]
    );
}
