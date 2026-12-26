//! Times that come again: `in June`, `at Christmas`, `on Sundays`, `in the
//! evening`.

use super::Phrase;
use super::holidays::{named, season_or_month};

/// Words that lead to one, without which a month may be a name.
const LEADING: [&str; 4] = ["in", "on", "at", "every"];

const DAYS: [&str; 7] =
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

/// Other times that come again, and the search for each.
const TIMES: [(&str, &str); 6] = [
    ("morning", "hour:5..11"),
    ("afternoon", "hour:12..17"),
    ("evening", "hour:18..22"),
    ("night", "(hour>=21 OR hour<5)"),
    ("weekend", "weekday:6..7"),
    ("weekday", "weekday:1..5"),
];

pub(super) fn phrase(words: &[&str]) -> Option<Phrase> {
    let led = usize::from(words.first().is_some_and(|word| LEADING.contains(word)));
    let the = usize::from(words.get(led) == Some(&"the"));
    let rest = words.get(led + the..).unwrap_or_default();
    let (count, search) = holiday(rest).or_else(|| Some((1, single(rest, led > 0)?)))?;
    let sure = led > 0;
    Some(Phrase { sure, ..Phrase::new(count + led + the, search) })
}

fn holiday(words: &[&str]) -> Option<(usize, String)> {
    let (name, from, to) = named(words)?;
    let on = |(month, day): (u8, u8)| format!("month:{month} day:{day}");
    let search = match (from, to) {
        _ if from == to => on(*from),
        _ if from.0 == to.0 => format!("month:{} day:{}..{}", from.0, from.1, to.1),
        _ => format!("(({}) OR ({}))", on(*from), on(*to)),
    };
    Some((name.len(), search))
}

/// A month, a season, a day of the week or a time of the day. A month
/// that is also a word needs to be led to.
fn single(words: &[&str], led: bool) -> Option<String> {
    let word = words.first()?;
    let one = word.strip_suffix('s').unwrap_or(word);
    let day = DAYS.iter().position(|day| *day == one).map(|at| format!("weekday:{}", at + 1));
    let time = TIMES.iter().find(|(time, _)| *time == one).map(|(_, search)| (*search).to_owned());
    let month = || months(one).filter(|_| led || !["may", "march"].contains(word));
    day.or(time).or_else(month)
}

/// The months of a season, or the month, in any year.
fn months(word: &str) -> Option<String> {
    let (_, (from, to)) = season_or_month(&[word], 2001)?;
    let (from, to) = (u8::from(from.month()), u8::from(to.month()));
    Some(match from.cmp(&to) {
        std::cmp::Ordering::Equal => format!("month:{from}"),
        std::cmp::Ordering::Less => format!("month:{from}..{to}"),
        std::cmp::Ordering::Greater => format!("(month:{from} OR month<={to})"),
    })
}
