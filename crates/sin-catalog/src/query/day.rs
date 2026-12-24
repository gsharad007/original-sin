//! The days a search asks for.

use super::Rule;
use super::asked::Test;
use crate::when::{self, Days, iso_text};

/// Which days are asked for, as `YYYY-MM-DD`, or the start of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Day {
    /// On it, or in that month or year.
    On(String),
    From(String),
    Before(String),
    /// No later than it, or than that month or year.
    To(String),
}

impl Day {
    /// Whether a photo taken on one of these days surely is of those asked
    /// for.
    pub(super) fn holds(&self, (from, to): Days) -> bool {
        let first = iso_text(from);
        let last = if from == to { first.clone() } else { iso_text(to) };
        match self {
            Self::On(asked) => first.starts_with(asked) && last.starts_with(asked),
            Self::From(start) => first >= *start,
            Self::Before(end) => last < *end,
            Self::To(end) => last < *end || last.starts_with(end),
        }
    }
}

/// Photos from days said in words: `1980s`, `june 1987`.
fn spoken(value: &str) -> Option<Rule> {
    let words = value.contains(|c: char| c.is_ascii_alphabetic());
    let (from, to) = when::said(value).filter(|_| words)?.days()?;
    Some(between(iso_text(from), iso_text(to)))
}

fn between(from: String, to: String) -> Rule {
    Rule::All([Day::From(from), Day::To(to)].map(rule).into())
}

const fn rule(day: Day) -> Rule {
    Rule::One(Test::Taken(day))
}

/// Photos of a day, month or year, since or before one, or from one to
/// another: `date:2019..2021`; or as roughly as said: `date:1980s`.
pub(super) fn asked(key: &str, value: &str) -> Option<Rule> {
    let day = value.to_owned();
    Some(match key {
        "year" | "date" | "on" => on(value),
        "after" | "from" => rule(Day::From(day)),
        "before" | "until" => rule(Day::Before(day)),
        _ => return None,
    })
}

fn on(value: &str) -> Rule {
    let ends = value.split_once("..").map(|(from, to)| between(from.to_owned(), to.to_owned()));
    ends.or_else(|| spoken(value)).unwrap_or_else(|| rule(Day::On(value.to_owned())))
}
