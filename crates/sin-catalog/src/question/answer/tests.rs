use super::super::tests::{asked, catalog};
use crate::{Collection, Query, Sort};

/// What the photos found answer.
fn answer(text: &str) -> Option<String> {
    let (catalog, question) = (catalog(), asked(text)?);
    let query = Query::parse(&question.search);
    let shown = catalog.select(&Collection::All, &query, Sort::default());
    question.answer(&catalog, &shown)
}

#[test]
fn the_photos_found_answer_the_question() {
    for (text, said) in [
        ("how many photos of Bo", Some("2 photos and 1 video")),
        ("how many videos in Paris", Some("0 photos")),
        ("who was in Rome", Some("Bo 2, Ada King 1, Cy 1")),
        ("who was with Bo in New York?", Some("Cy 1")),
        ("where was Bo", Some("Rome 2, New York 1")),
        ("when did we last go to Rome?", Some("First 6 July 2019, last 25 December 2020")),
        ("when was Ada in Paris", Some("No date is known")),
        ("who was in Paris", Some("None is named")),
        ("photos of Bo", None),
    ] {
        assert_eq!(answer(text).as_deref(), said, "{text}");
    }
}
