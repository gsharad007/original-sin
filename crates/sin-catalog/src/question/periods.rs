//! Stretches of time: `last summer`, `in June 2019`, `three years ago`,
//! `between 2015 and 2018`, `since March 2020`.

use time::{Date, Duration, Month};

use super::holidays::{holiday, season_or_month};
use super::words::number;
use super::{Phrase, holidays};
use crate::when::{Days, When, iso_text, said};

/// Words that may lead to a stretch of time.
const LEADING: [&str; 6] = ["in", "on", "at", "during", "from", "over"];

/// Days said by the next words, and how many words those are.
type Said = (usize, Days);

pub(super) fn phrase(words: &[&str], today: Date) -> Option<Phrase> {
    between(words, today).or_else(|| bounded(words, today)).or_else(|| within(words, today))
}

/// The search for photos of these days.
pub(super) fn of_days((from, to): Days) -> String {
    let (from, to) = (iso_text(from), iso_text(to));
    if from == to { format!("date:{from}") } else { format!("date:{from}..{to}") }
}

fn tail<'w, 'a>(words: &'w [&'a str], from: usize) -> &'w [&'a str] {
    words.get(from..).unwrap_or_default()
}

/// `between 2015 and 2018`, `from May to July 2019`.
fn between(words: &[&str], today: Date) -> Option<Phrase> {
    if !matches!(words.first(), Some(&("between" | "from"))) {
        return None;
    }
    let (first, (from, _)) = period(tail(words, 1), today)?;
    let joined = words.get(first + 1).filter(|word| ["and", "to", "until", "till"].contains(word));
    let (last, (_, to)) = joined.and_then(|_| period(tail(words, first + 2), today))?;
    Some(Phrase::new(first + last + 2, of_days((from, to))).sure())
}

/// Words that make a stretch of time a bound, the search for it, and
/// whether it is from the day after.
const BOUNDS: [(&str, &str, bool); 5] = [
    ("since", "after:", false),
    ("after", "after:", true),
    ("before", "before:", false),
    ("until", "before:", true),
    ("till", "before:", true),
];

/// `since 2019`, `after June 2019`, `before last summer`, `until 2010`.
fn bounded(words: &[&str], today: Date) -> Option<Phrase> {
    let (_, search, beyond) = BOUNDS.iter().find(|(word, ..)| Some(word) == words.first())?;
    let (count, (from, to)) = period(tail(words, 1), today)?;
    let day = if *beyond { to.next_day()? } else { from };
    Some(Phrase::new(count + 1, format!("{search}{}", iso_text(day))).sure())
}

/// `last summer`, `in 2019`, and `2019` alone, which may be a name.
fn within(words: &[&str], today: Date) -> Option<Phrase> {
    let led = usize::from(words.first().is_some_and(|word| LEADING.contains(word)));
    let (count, days) = period(tail(words, led), today)?;
    let sure = led > 0 || dated(words).is_none();
    Some(Phrase { sure, ..Phrase::new(count + led, of_days(days)) })
}

/// The days the next words say, after a `the`.
fn period(words: &[&str], today: Date) -> Option<Said> {
    let the = usize::from(words.first() == Some(&"the"));
    let words = tail(words, the);
    let found = near(words, today)
        .or_else(|| past(words, today))
        .or_else(|| ago(words, today))
        .or_else(|| dated(words));
    found.map(|(count, days)| (count + the, days))
}

/// `today`, `yesterday`, `this month`, `last week`, `last summer`.
fn near(words: &[&str], today: Date) -> Option<Said> {
    match *words {
        ["today", ..] => Some((1, days_back(today, 0))),
        ["yesterday", ..] => Some((1, days_back(today, 1))),
        ["this", ref rest @ ..] => turned(rest, today, false),
        ["last" | "past", ref rest @ ..] => turned(rest, today, true),
        _ => None,
    }
}

/// The `week` or `summer` of now, or the one before it.
fn turned(words: &[&str], today: Date, over: bool) -> Option<Said> {
    let unit = whole(words.first()?, i32::from(over), today).map(|days| (1, days));
    let found = unit.or_else(|| latest(words, today, over));
    found.map(|(count, days)| (count + 1, days))
}

const fn days_back(today: Date, days: i64) -> Days {
    let day = today.saturating_sub(Duration::days(days));
    (day, day)
}

/// The day, month, year or week this many before today's.
fn whole(unit: &str, back: i32, today: Date) -> Option<Days> {
    match unit.trim_end_matches('s') {
        "day" | "night" => Some(days_back(today, back.into())),
        "month" => month_at(months_on(today, -back)),
        "year" => When::years(today.year() - back, today.year() - back)?.days(),
        unit => in_week(unit, back, today),
    }
}

fn in_week(unit: &str, back: i32, today: Date) -> Option<Days> {
    let (first, last) = match unit {
        "week" => (0, 6),
        "weekend" => (5, 6),
        _ => return None,
    };
    let past = i64::from(today.weekday().number_days_from_monday()) + 7 * i64::from(back);
    Some((days_back(today, past - first).0, days_back(today, past - last).0))
}

fn month_at(day: Date) -> Option<Days> {
    let month: (i32, Month) = (day.year(), day.month());
    When::months(month, month)?.days()
}

/// The same day this many months on, or the month's last if it is shorter.
pub(super) fn months_on(day: Date, months: i32) -> Date {
    let month = day.year() * 12 + i32::from(u8::from(day.month())) - 1 + months;
    let (year, month) = (month.div_euclid(12), month.rem_euclid(12) + 1);
    let month = u8::try_from(month).ok().and_then(|month| Month::try_from(month).ok());
    let month = month.unwrap_or(Month::January);
    let last = month.length(year);
    Date::from_calendar_date(year, month, day.day().min(last)).unwrap_or(day)
}

/// The latest summer, June or Christmas over by today, or this year's.
fn latest(words: &[&str], today: Date, over: bool) -> Option<Said> {
    let in_year = |year| holiday(words, year).or_else(|| season_or_month(words, year));
    let years = (0..3).map(|back| today.year() - back);
    let mut found = years.filter_map(in_year);
    found.find(|(_, (_, to))| !over || *to < today)
}

/// `last three weeks`, `past 10 days`: those up to today.
fn past(words: &[&str], today: Date) -> Option<Said> {
    let ["last" | "past", many, unit, ..] = *words else { return None };
    let from = moved(today, many, unit)?;
    Some((3, (from.next_day()?, today)))
}

/// Each unit of time, in days and in months.
const UNITS: [(&str, i32, i32); 5] =
    [("day", 1, 0), ("night", 1, 0), ("week", 7, 0), ("month", 0, 1), ("year", 0, 12)];

/// The day this many units before today.
fn moved(today: Date, many: &str, unit: &str) -> Option<Date> {
    let unit = unit.trim_end_matches('s');
    let (_, days, months) = UNITS.iter().find(|(name, ..)| *name == unit)?;
    let many = number(many)?;
    Some(months_on(days_back(today, i64::from(many * days)).0, -many * months))
}

/// `three years ago`, `a month ago`: all of that year or month.
fn ago(words: &[&str], today: Date) -> Option<Said> {
    let [many, unit, "ago", ..] = *words else { return None };
    let many = if matches!(many, "a" | "an") { 1 } else { number(many)? };
    Some((3, whole(unit, many, today)?))
}

/// `June 2019`, `14 June 2019`, `Christmas 2019`, `the 80s`.
fn dated(words: &[&str]) -> Option<Said> {
    let decade = holidays::decade(words.first()?).map(|days| (1, days));
    let written = || (1..=3).rev().find_map(|count| written(words.get(..count)?));
    decade.or_else(written).or_else(|| holidays::with_year(words))
}

/// The days that just these words say, a number among them.
fn written(words: &[&str]) -> Option<Said> {
    let text = words.join(" ");
    let days = said(&text)?.days()?;
    text.contains(|c: char| c.is_ascii_digit()).then_some((words.len(), days))
}
