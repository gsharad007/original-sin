//! When files were taken, as their names say.
//!
//! Phones, messengers and screenshots name files by the time, as in
//! `IMG_20190509_154733`, `Screenshot_2019-04-16-11-19-37`,
//! `signal-2020-10-26-163832` or `IMG-20190816-WA0001`. Where neither a file
//! nor anything beside it says when it was taken, its name still does.

use time::{Date, Month, PrimitiveDateTime, Time};

use crate::moment::{LocalSecond, UtcSecond};

/// What may stand between the parts of a date or time.
const GAPS: [char; 4] = ['-', '_', '.', ' '];
/// What goes before a number of thousandths of seconds since 1970.
const COUNTED: [&str; 2] = ["FB_IMG_", "mmexport"];

/// When a file's name says it was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// At this second, by the clock of the place.
    At(LocalSecond),
    /// At this second, in universal time.
    Universal(UtcSecond),
    /// On the day of this noon.
    On(LocalSecond),
}

impl Named {
    /// What a file's name, without its ending, says; none if it holds no
    /// date.
    #[must_use]
    pub fn by(stem: &str) -> Option<Self> {
        let count = COUNTED.iter().find_map(|before| stem.strip_prefix(before));
        count.map_or_else(|| Self::dated(stem), |count| counted(count).map(Self::Universal))
    }

    fn dated(stem: &str) -> Option<Self> {
        let (date, rest) = dates_in(stem).next()?;
        let noon = Time::from_hms(12, 0, 0).ok()?;
        let Some(time) = time(rest) else { return Some(Self::On(second(date, noon))) };
        let second = second(date, time);
        // WHY: only Google's own phones name their files in universal time
        let is_universal = stem.starts_with("PXL_");
        let universal = || Self::Universal(UtcSecond::from_unix(second.unix()));
        Some(if is_universal { universal() } else { Self::At(second) })
    }
}

const fn second(date: Date, time: Time) -> LocalSecond {
    LocalSecond::from_unix(PrimitiveDateTime::new(date, time).assume_utc().unix_timestamp())
}

/// The second that so many thousandths after 1970 are in.
fn counted(mut text: &str) -> Option<UtcSecond> {
    let seconds = number(&mut text, 10)?;
    number(&mut text, 3)?;
    (digits(text) == 0).then(|| UtcSecond::from_unix(seconds))
}

/// Each date in the text, with what comes after it.
fn dates_in(text: &str) -> impl Iterator<Item = (Date, &str)> {
    let starts = text.char_indices().filter(|(at, _)| {
        let before = text.get(..*at).unwrap_or_default();
        !before.ends_with(|letter: char| letter.is_ascii_digit())
    });
    starts.filter_map(|(at, _)| date_at(text.get(at..)?))
}

/// The date the text starts with, such as `2019-08-16`, `2019_08_16` or
/// `20190816`, and what comes after it.
pub(crate) fn date_at(mut text: &str) -> Option<(Date, &str)> {
    let year = number(&mut text, 4).filter(|year| (1900..2100).contains(year))?;
    let gap = gap(text);
    let (month, day) = (part(&mut text, gap)?, part(&mut text, gap)?);
    let more = digits(text);
    let is_apart = more == 0 || (gap.is_none() && more >= 6);
    let month = Month::try_from(month).ok().filter(|_| is_apart)?;
    Some((Date::from_calendar_date(i32::try_from(year).ok()?, month, day).ok()?, text))
}

/// The time the text after a date starts with, if it is one of a day of
/// twenty-four hours.
fn time(text: &str) -> Option<Time> {
    let mut text = after_gap(text);
    let hour = part(&mut text, None)?;
    let gap = gap(text);
    let (minute, second) = (part(&mut text, gap)?, part(&mut text, gap)?);
    let half = text.trim_start();
    let is_half = half.starts_with("AM") || half.starts_with("PM");
    Time::from_hms(hour, minute, second).ok().filter(|_| !is_half)
}

/// The text without what parts a time from the date before it.
fn after_gap(text: &str) -> &str {
    let gapped = || text.strip_prefix(|letter| GAPS.contains(&letter) || letter == 'T');
    text.strip_prefix(" at ").or_else(gapped).unwrap_or(text)
}

fn gap(text: &str) -> Option<char> {
    text.chars().next().filter(|letter| GAPS.contains(letter) || *letter == ':')
}

/// Two digits, after the gap if there is one.
fn part(text: &mut &str, gap: Option<char>) -> Option<u8> {
    if let Some(gap) = gap {
        *text = text.strip_prefix(gap)?;
    }
    number(text, 2).and_then(|number| u8::try_from(number).ok())
}

/// Takes a number of so many digits off the start.
fn number(text: &mut &str, length: usize) -> Option<i64> {
    let (number, rest) = text.split_at_checked(length)?;
    *text = rest;
    (digits(number) == length).then(|| number.parse().ok())?
}

/// How many digits the text starts with.
fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

#[cfg(test)]
mod tests;
