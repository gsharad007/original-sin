//! Dates known only roughly, as people say them: `June 1987`,
//! `summer 1987`, `about 1987`, `1980s`, `1983-1987`.

use time::Month;

use super::{Days, When};

/// What goes before a year that is not sure.
const ABOUT: [&str; 7] = ["about ", "around ", "circa ", "ca. ", "ca ", "c. ", "~"];
/// What goes between the first and the last of a range.
const TO: [&str; 6] = [" to ", "..", "\u{2013}", " - ", "/", "-"];
/// The seasons, by their first month.
const SEASONS: [(&str, Month); 5] = [
    ("spring", Month::March),
    ("summer", Month::June),
    ("autumn", Month::September),
    ("fall", Month::September),
    ("winter", Month::December),
];

/// The days the words say, if they say any.
pub(super) fn parse(text: &str) -> Option<When> {
    let text = text.trim().to_lowercase();
    one(&text).or_else(|| TO.iter().find_map(|to| range(text.split_once(to)?)))
}

fn range((from, to): (&str, &str)) -> Option<When> {
    let ((from, _), (_, to)) = (days(from)?, days(to)?);
    (from < to).then_some(When::Between(from, to))
}

fn days(text: &str) -> Option<Days> {
    let text = text.trim();
    one(text).or_else(|| super::parse(text).map(When::At))?.days()
}

fn one(text: &str) -> Option<When> {
    let whole = |text| year(text).and_then(|year| When::years(year, year));
    whole(text).or_else(|| about(text)).or_else(|| decade(text)).or_else(|| named(text))
}

/// A date with its month, by name or number.
fn named(text: &str) -> Option<When> {
    let words = text.split(' ').filter(|word| !word.is_empty());
    match words.collect::<Vec<_>>()[..] {
        [one] => numbered(one),
        [word, year] => part(word, self::year(year)?),
        [day, month, year] => on((day, month), self::year(year)?),
        _ => None,
    }
}

/// A year and the ones beside it.
fn about(text: &str) -> Option<When> {
    let said = ABOUT.iter().find_map(|about| text.strip_prefix(about));
    let year = year(said.or_else(|| text.strip_suffix('?'))?.trim())?;
    When::years(year - 1, year + 1)
}

fn decade(text: &str) -> Option<When> {
    let text = text.strip_prefix("the ").unwrap_or(text);
    let first = text.strip_suffix("'s").or_else(|| text.strip_suffix('s'));
    let tens = first.and_then(|first| first.strip_suffix('0')).or_else(|| text.strip_suffix('x'));
    let year = year(&format!("{}0", tens?))?;
    When::years(year, year + 9)
}

/// A year and the number of a month: `1987-06`.
fn numbered(text: &str) -> Option<When> {
    let (year, month) = text.split_once('-')?;
    let number = month.parse::<u8>().ok().filter(|_| month.len() == 2)?;
    month_of(self::year(year)?, Month::try_from(number).ok()?)
}

/// A month or a season of a year.
fn part(word: &str, year: i32) -> Option<When> {
    month_named(word).and_then(|month| month_of(year, month)).or_else(|| season(word, year))
}

/// A day, as `14 June 1987` or `June 14, 1987`.
fn on((day, month): (&str, &str), year: i32) -> Option<When> {
    let (day, month) = if month_named(month).is_some() { (day, month) } else { (month, day) };
    let day = day.trim_end_matches(|c: char| !c.is_ascii_digit());
    let month = u8::from(month_named(month)?);
    super::parse(&format!("{year}-{month}-{day}")).map(When::At)
}

fn month_of(year: i32, month: Month) -> Option<When> {
    When::months((year, month), (year, month))
}

fn season(word: &str, year: i32) -> Option<When> {
    let (_, first) = SEASONS.into_iter().find(|(season, _)| *season == word)?;
    let last = first.nth_next(2);
    When::months((year, first), (if first == Month::December { year + 1 } else { year }, last))
}

/// The month whose name this is, or how it starts.
fn month_named(word: &str) -> Option<Month> {
    let word = word.trim_end_matches(['.', ',']);
    let months = (1..=12).filter_map(|number| Month::try_from(number).ok());
    let mut named = months.filter(|month| month.to_string().to_lowercase().starts_with(word));
    named.next().filter(|_| word.len() >= 3)
}

fn year(text: &str) -> Option<i32> {
    let digits = text.len() == 4 && text.bytes().all(|digit| digit.is_ascii_digit());
    text.parse().ok().filter(|year| digits && *year >= 1000)
}

#[cfg(test)]
mod tests;
