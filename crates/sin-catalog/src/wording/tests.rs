use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};

use super::*;
use crate::entry::PlaceName;
use crate::meta::{Edit, Face, Meta};
use crate::{Albums, Catalog};

fn photo(people: &[&str], place: bool, caption: Option<&str>) -> Entry {
    let local = LocalSecond::parse_exif("2019:06:14 10:00:00");
    let bare =
        Facts::bare("a/IMG_7.JPG".into(), MediaKind::Photo, ContentHash::from_bytes([0; 32]));
    let face = |name: &&str| Face { name: (*name).to_owned(), area: None };
    let people = people.iter().map(face).collect();
    let meta = Meta { people, caption: caption.map(str::to_owned), ..Meta::default() };
    let mut entry = Entry::new(Facts { local, ..bare }, meta);
    let rome = PlaceName { city: "Rome".into(), country: "Italy".into() };
    entry.place_name = place.then_some(rome.into());
    entry
}

#[test]
fn each_photo_fills_in_its_own_details() {
    let photo = photo(&["Ada", "Bo", "Cy"], true, Some("A walk"));
    for (pattern, said) in [
        ("{people} in {place}, {date}", "Ada, Bo and Cy in Rome, Italy, 14 June 2019"),
        ("{caption} ({name})", "A walk (IMG_7)"),
        ("Just words {here}", "Just words {here}"),
    ] {
        assert_eq!(filled(pattern, &photo), said);
    }
}

#[test]
fn a_photo_of_which_nothing_is_known_keeps_its_caption() {
    let photos = vec![photo(&["Ada"], false, Some("One")), photo(&[], false, Some("Two"))];
    let mut catalog = Catalog::new(photos, Albums::default());
    let edit = Edit::Caption(Some("{people} in {place}".to_owned()));
    assert_eq!(catalog.apply(&[0, 1], &edit).len(), 1);
    let mut captions: Vec<_> = catalog.entries().iter().filter_map(Entry::caption).collect();
    captions.sort_unstable();
    assert_eq!(captions, ["Ada", "Two"]);
}

#[test]
fn what_is_not_known_goes_with_the_words_that_lead_to_it() {
    for (who, there, pattern, said) in [
        (&["Ada"][..], false, "{people} in {place}, {date}", "Ada, 14 June 2019"),
        (&[], true, "{people} in {place}, {date}", "Rome, Italy, 14 June 2019"),
        (&[], false, "{people} in {place}, {date}", "14 June 2019"),
        (&["Ada"], false, "Wedding of {people} taken with {camera}", "Wedding of Ada"),
        (&[], false, "{people}, {camera}", ""),
    ] {
        assert_eq!(filled(pattern, &photo(who, there, None)), said, "{pattern}");
    }
}
