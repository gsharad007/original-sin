//! Seasons, months and the holidays that fall on the same days each year.

use time::{Date, Month};

use crate::when::{Days, When, said};

/// A holiday's words, its first day and its last, as month and day. One
/// that ends in January does so the year after.
pub(super) type Holiday = (&'static [&'static str], (u8, u8), (u8, u8));

pub(super) const HOLIDAYS: [Holiday; 11] = [
    (&["christmas", "eve"], (12, 24), (12, 24)),
    (&["christmas", "day"], (12, 25), (12, 25)),
    (&["christmas"], (12, 24), (12, 26)),
    (&["xmas"], (12, 24), (12, 26)),
    (&["boxing", "day"], (12, 26), (12, 26)),
    (&["new", "year", "'s", "eve"], (12, 31), (12, 31)),
    (&["new", "year", "'s", "day"], (1, 1), (1, 1)),
    (&["new", "year"], (12, 31), (1, 1)),
    (&["halloween"], (10, 31), (10, 31)),
    (&["valentine", "'s", "day"], (2, 14), (2, 14)),
    (&["valentines"], (2, 14), (2, 14)),
];

/// The holiday the words start with.
pub(super) fn named(words: &[&str]) -> Option<&'static Holiday> {
    HOLIDAYS.iter().find(|(name, ..)| words.starts_with(name))
}

/// That holiday in the year, and how many words name it.
pub(super) fn holiday(words: &[&str], year: i32) -> Option<(usize, Days)> {
    let (name, from, to) = *named(words)?;
    let day = |year, (month, day): (u8, u8)| {
        Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
    };
    let end = if to < from { year + 1 } else { year };
    Some((name.len(), (day(year, from)?, day(end, to)?)))
}

/// The season or the month the first word names, in the year.
pub(super) fn season_or_month(words: &[&str], year: i32) -> Option<(usize, Days)> {
    Some((1, said(&format!("{} {year}", words.first()?))?.days()?))
}

/// `Christmas 2019`.
pub(super) fn with_year(words: &[&str]) -> Option<(usize, Days)> {
    let (name, ..) = named(words)?;
    let year = words.get(name.len())?.parse().ok().filter(|year| (1800..=9999).contains(year))?;
    holiday(words, year).map(|(count, days)| (count + 1, days))
}

/// The decades by name, from the twenties.
const DECADES: [&str; 8] =
    ["twenties", "thirties", "forties", "fifties", "sixties", "seventies", "eighties", "nineties"];

/// `80s`, `eighties`.
pub(super) fn decade(word: &str) -> Option<Days> {
    let said = (2..).zip(DECADES).find(|(_, said)| *said == word).map(|(tens, _)| tens);
    let digits = || word.strip_suffix("0s").filter(|tens| tens.len() == 1)?.parse().ok();
    let first = 1900 + 10 * said.or_else(digits)?;
    When::years(first, first + 9)?.days()
}
