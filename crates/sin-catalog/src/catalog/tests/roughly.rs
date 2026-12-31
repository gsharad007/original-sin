//! Photos of which only roughly is known when they were taken.

use super::*;
use crate::when::{When, said};

/// Scans the scanner dated 2020, dated by the user as said, and one photo
/// of June 1987.
fn scans(dates: &[&str]) -> Catalog {
    let named = dates.iter().map(|date| (format!("{date}.jpg"), said(date)));
    let entry = |(name, taken): (String, Option<When>)| {
        let meta = Meta { taken, ..Meta::default() };
        entry(&name, Some("2020:02:02 10:00:00"), meta)
    };
    Catalog::new(named.map(entry).collect(), Albums::default())
}

fn all() -> Catalog {
    scans(&["1987-06-14", "June 1987", "summer 1987", "1987", "1980s", "about 1987", ""])
}

fn asked(query: &str) -> Vec<String> {
    let catalog = all();
    names(&catalog, &catalog.select(&Collection::All, &Query::parse(query), Sort::default()))
}

#[test]
fn each_is_counted_and_found_no_more_closely_than_is_known() {
    let catalog = all();
    let overview = catalog.overview();
    let in_1987 = Year { year: 1987, count: 4, months: vec![(6, 2)] };
    assert_eq!(overview.years[1], in_1987);
    let roughly: Vec<_> = overview.roughly.iter().map(|(w, n)| (w.to_string(), *n)).collect();
    assert_eq!(roughly, [("1980s".to_owned(), 1), ("About 1987".to_owned(), 1)]);
    let shown = |collection| pick_from(&catalog, &collection).len();
    assert_eq!(shown(Collection::Year(1987)), 4);
    assert_eq!([1980, 1989].map(|year| shown(Collection::Year(year))), [0, 0], "nor of its ends");
    assert_eq!(shown(Collection::Month(1987, 6)), 2);
    assert_eq!(shown(Collection::Roughly(overview.roughly[0].0)), 1);
    assert_eq!(shown(Collection::OnThisDay(1, 1)), 0, "none is known to be of New Year");
    let near = [(6, 14), (6, 13), (5, 14)].map(|(month, day)| Collection::OnThisDay(month, day));
    assert_eq!(near.map(shown), [1, 0, 0]);
    assert_eq!(shown(Collection::Undated), 0);
}

#[test]
fn a_search_finds_those_surely_of_the_days_asked_for() {
    assert_eq!(asked("date:1987-06"), ["1987-06-14.jpg", "June 1987.jpg"]);
    assert_eq!(asked("date:\"june 1987\""), ["1987-06-14.jpg", "June 1987.jpg"]);
    assert_eq!(asked("year:1987").len(), 4);
    assert_eq!(asked("date:1980s").len(), 6);
    assert_eq!(asked("before:1987-07"), ["1987-06-14.jpg", "June 1987.jpg"]);
    assert_eq!(asked("is:roughly").len(), 5);
}

#[test]
fn they_stand_where_their_days_start_and_no_shift_moves_them() {
    let mut catalog = all();
    let order = pick_from(&catalog, &Collection::Year(1987));
    assert_eq!(order, ["1987-06-14.jpg", "summer 1987.jpg", "June 1987.jpg", "1987.jpg"]);
    let everything: Vec<usize> = (0..catalog.entries().len()).collect();
    assert_eq!(catalog.shift_dates(&everything, 60).len(), 2, "the two whose moment is known");
    assert_eq!(catalog.events(), []);
}
