//! Whether what is shown surely stays as it was when something is said of
//! some of the photos shown.

use super::*;

/// Whether the photos shown stay when `edit` is made to the first of
/// Paris, Rome, an old one and one of no known day.
fn stays_after(edit: &Edit, shown: (&Collection, &str, SortKey)) -> bool {
    let mut catalog = catalog();
    let at = catalog.find(Path::new("2023/paris.jpg")).expect("Paris");
    let before = catalog.apply(&[at], edit);
    assert_eq!(before.len(), 1);
    let (collection, words, key) = shown;
    let sort = Sort { key, ..Sort::default() };
    catalog.stays((collection, &Query::parse(words), sort), &before)
}

#[test]
fn photos_stay_unless_a_change_takes_one_in_or_out_or_elsewhere() {
    let (all, by_date) = (Collection::All, SortKey::Date);
    let (star, love) = (Edit::Rate(Rating::default()), Edit::Favorite(false));
    assert!(stays_after(&star, (&all, "", by_date)) && stays_after(&love, (&all, "", by_date)));
    assert!(!stays_after(&star, (&all, "", SortKey::Rating)), "it has another place");
    assert!(stays_after(&love, (&all, "", SortKey::Rating)));
    assert!(!stays_after(&love, (&Collection::Favorites, "", by_date)), "it is one no more");
    assert!(!stays_after(&star, (&all, "rating>=4", by_date)), "it is searched for no more");
    assert!(!stays_after(&Edit::Place(None), (&all, "", by_date)));
    let dated = Edit::Taken(LocalSecond::parse_exif("1999:01:01 10:00:00").map(When::At));
    assert!(!stays_after(&dated, (&all, "", by_date)));
}

#[test]
fn groups_and_many_photos_are_chosen_again() {
    let catalog = catalog();
    let shown = |collection, count| {
        let meta = catalog.entries()[0].meta.clone();
        let before = vec![(0, meta); count];
        catalog.stays((&collection, &Query::default(), Sort::default()), &before)
    };
    assert!(shown(Collection::All, 512) && !shown(Collection::All, 513));
    assert!(!shown(Collection::Bursts, 1));
    let unknown = [(99, catalog.entries()[0].meta.clone())];
    let all = (&Collection::All, &Query::default(), Sort::default());
    assert!(!catalog.stays(all, &unknown), "a photo no longer there");
}

#[test]
fn a_town_is_told_from_another_of_its_name() {
    assert_eq!(pick(&Collection::Town("Paris".into(), "France".into())), ["paris.jpg"]);
    assert_eq!(pick(&Collection::Town("Paris".into(), "United States".into())).len(), 0);
}

#[test]
fn photos_say_their_month_and_place_or_that_they_have_none() {
    let catalog = catalog();
    let [paris, unknown] =
        ["2023/paris.jpg", "misc/none.png"].map(|path| catalog.find(Path::new(path)).expect("one"));
    let months = catalog.months(&[paris, unknown, 99]);
    let [month, others @ ..] = &months[..] else { panic!("one for each photo") };
    let may = month.map(|(from, to)| (from.to_string(), to.to_string()));
    assert_eq!(may, Some(("2023-05-01".into(), "2023-05-31".into())));
    assert_eq!(others, [None, None]);
    assert_eq!(catalog.placed(&[paris, unknown, 99]).len(), 1);
}
