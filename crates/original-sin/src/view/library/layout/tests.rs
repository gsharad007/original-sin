//! Where thumbnails go.

use super::*;

/// The days typed so, such as `June 2023`.
fn on(text: &str) -> Period {
    sin_catalog::when::said(text).and_then(When::days)
}

#[test]
fn a_page_is_the_rows_wholly_in_view() {
    let layout = Layout::plain(40, (4, 100.0));
    assert_eq!(layout.page(Rangef::new(0.0, 520.0)), 5);
    assert_eq!(layout.page(Rangef::new(50.0, 520.0)), 4);
    assert_eq!(layout.page(Rangef::new(10.0, 60.0)), 1, "none fits, but it still moves");
}

#[test]
fn squares_fill_the_width() {
    assert_eq!(squares(50.0, 100.0), (1, 50.0));
    let (columns, side) = squares(1000.0, 144.0);
    assert_eq!(columns, 7);
    assert!((7.0f32.mul_add(side, 6.0 * GAP) - 1000.0).abs() < 0.01);
}

#[test]
fn each_month_that_fills_a_row_gets_a_heading() {
    let periods = [vec![on("June 2023"); 5], vec![on("May 2023"); 2], vec![None; 1]].concat();
    let layout = Layout::by_period(&periods, (3, 100.0));
    let rows: Vec<_> = layout.rows.iter().map(|r| (r.first, r.count)).collect();
    assert_eq!(rows, [(0, 3), (3, 2), (5, 3)]);
    let headings: Vec<_> = layout.rows.iter().filter_map(|r| r.heading.as_deref()).collect();
    assert_eq!(headings, ["June 2023", "May 2023 and no date"]);
    assert!((layout.rows[0].top - HEADING).abs() < 0.01);
    assert!((layout.height - 3.0f32.mul_add(100.0 + GAP, 2.0 * HEADING)).abs() < 0.01);
}

#[test]
fn runs_are_named_by_the_days_they_span() {
    let named = |first, last| name_of((on(first), on(last)));
    assert_eq!(named("June 2023", "May 2023"), "May \u{2013} June 2023");
    assert_eq!(named("June 2023", "December 2022"), "December 2022 \u{2013} June 2023");
    assert_eq!(named("1980s", "1980s"), "1980s");
    assert_eq!(named("June 1987", "1980s"), "1980s \u{2013} June 1987");
    assert_eq!(named("", ""), "No date");
}

#[test]
fn moving_down_keeps_the_column_where_it_can() {
    let layout = Layout::plain(8, (3, 100.0));
    assert_eq!(layout.rows.len(), 3);
    assert_eq!(layout.down(1, 1), 3);
    assert_eq!(layout.down(5, 1), 2, "the last row has two");
    assert_eq!(layout.down(7, 1), 0);
    assert_eq!(layout.down(4, -9), -3);
    assert_eq!(Layout::default().down(0, 1), 0);
}

#[test]
fn only_the_rows_in_view_are_drawn() {
    let layout = Layout::plain(300, (3, 100.0));
    let seen = layout.between(Rangef::new(1040.0, 1240.0));
    assert!(seen.len() <= 4, "{}", seen.len());
    assert!(seen.first().is_some_and(|row| row.top <= 1040.0));
    assert!(seen.last().is_some_and(|row| row.top + 100.0 >= 1240.0));
    assert_eq!(layout.row_of(299), Some(99));
}
