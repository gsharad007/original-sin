use super::*;
use crate::when::said;

/// How the date typed is written in a file name, and in XMP for every
/// program and for this one.
fn written(typed: &str) -> [Option<String>; 3] {
    let when = said(typed).expect("a date");
    [when.short(), when.xmp_text(), when.xmp_days()]
}

#[test]
fn each_date_is_written_as_well_as_it_can_be_and_read_back() {
    let some = |texts: [&str; 3]| texts.map(|t| (!t.is_empty()).then(|| t.to_owned()));
    for (typed, texts) in [
        ("2024-03-01 10:00", ["2024-03-01", "2024-03-01T10:00:00", ""]),
        ("14 June 1987", ["1987-06-14", "1987-06-14T00:00:00", ""]),
        ("June 1987", ["1987-06", "1987-06", ""]),
        ("1987", ["1987", "1987", ""]),
        ("summer 1987", ["1987", "1987", "1987-06-01/1987-08-31"]),
        ("1980s", ["1980-1989", "", "1980-01-01/1989-12-31"]),
    ] {
        assert_eq!(written(typed), some(texts), "{typed}");
        let [_, text, days] = written(typed);
        assert_eq!(said(&days.or(text).expect("written")), said(typed), "{typed}");
    }
}

#[test]
fn a_day_is_shown_by_its_month_but_a_rough_date_as_it_is() {
    let shown = |typed: &str| {
        let days = said(typed).and_then(When::days).expect("days");
        days_text(whole_month(days))
    };
    assert_eq!(shown("2024-02-10"), "February 2024");
    assert_eq!(shown("1983-1987"), "1983 \u{2013} 1987");
    assert_eq!(shown("1987-06-14..1987-07-03"), "14 June \u{2013} 3 July 1987");
}
