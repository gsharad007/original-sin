//! Numbers a search compares: `rating>=3`, `iso:100..400`, `shutter<1/500`.

use std::cmp::Ordering;

use sin_cast::{NearestFrom, SaturatingFrom};

use super::Rule;
use super::asked::{Test, sides};
use crate::entry::Entry;
use crate::when::month_of;

/// How a photo's number is to stand to the one asked for: any of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Compare(&'static [Ordering]);

/// A number, counted in millionths so that `2.8` is exactly `2.8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Number(i64);

/// Which of a photo's numbers, by its row in [`MEASURES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Measure(usize);

/// What a search calls a number, and the photo's own if it is known.
type Measured = (&'static [&'static str], fn(&Entry) -> Option<f64>);

const MEASURES: [Measured; 13] = [
    (&["rating", "stars"], |entry| Some(entry.meta.rating.stars().into())),
    (&["iso"], |entry| Some(entry.facts.shot.as_deref()?.iso?.into())),
    (&["aperture", "f", "fnumber"], |entry| entry.facts.shot.as_deref()?.aperture),
    (&["mm", "focal"], |entry| entry.facts.shot.as_deref()?.focal),
    (&["shutter", "exposure", "speed"], |entry| entry.facts.shot.as_deref()?.exposure),
    (&["width"], |entry| Some(sides(entry)?.0.into())),
    (&["height"], |entry| Some(sides(entry)?.1.into())),
    (&["mp", "megapixels"], |entry| Some(f64::nearest_from(entry.facts.shape?.pixels()) / 1e6)),
    (&["size", "bytes"], |entry| Some(f64::nearest_from(entry.facts.bytes) / 1_048_576.0)),
    (&["month"], |entry| Some(month_of(entry.days()?)?.1.into())),
    (&["day"], |entry| Some(entry.date()?.day().into())),
    (&["weekday"], |entry| Some(entry.date()?.weekday().number_from_monday().into())),
    (&["hour"], |entry| Some(f64::nearest_from(entry.local()?.unix().rem_euclid(86_400) / 3_600))),
];

const LEAST: Compare = Compare(&[Ordering::Equal, Ordering::Greater]);
const MOST: Compare = Compare(&[Ordering::Less, Ordering::Equal]);
const EXACTLY: Compare = Compare(&[Ordering::Equal]);

const OPERATORS: [(&str, Compare); 6] = [
    (">=", LEAST),
    ("<=", MOST),
    (">", Compare(&[Ordering::Greater])),
    ("<", Compare(&[Ordering::Less])),
    ("=", EXACTLY),
    (":", EXACTLY),
];

/// What a number's last letters multiply it by.
const UNITS: [(&str, f64); 6] =
    [("mb", 1.0), ("gb", 1024.0), ("kb", 1.0 / 1024.0), ("mm", 1.0), ("mp", 1.0), ("s", 1.0)];

impl Compare {
    pub(super) fn holds(self, value: Number, bound: Number) -> bool {
        self.0.contains(&value.cmp(&bound))
    }
}

impl Number {
    fn of(value: f64) -> Self {
        Self(i64::saturating_from((value * 1e6).round()))
    }

    /// `2.8`, `1/250`, `20mb`.
    fn parse(text: &str) -> Option<Self> {
        let unit = UNITS.iter().find_map(|(unit, by)| Some((text.strip_suffix(unit)?, *by)));
        let (text, by) = unit.unwrap_or((text, 1.0));
        let (over, under) = text.split_once('/').unwrap_or((text, "1"));
        let value = plain(over)? / plain(under).filter(|under| *under > 0.0)?;
        Some(Self::of(value * by))
    }
}

fn plain(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|value: &f64| value.is_finite())
}

impl Measure {
    fn named(word: &str) -> Option<Self> {
        MEASURES.iter().position(|(words, _)| words.contains(&word)).map(Self)
    }

    /// The photo's own number, if it is known.
    pub(super) fn of(self, entry: &Entry) -> Option<Number> {
        MEASURES.get(self.0).and_then(|(_, of)| of(entry)).map(Number::of)
    }

    fn asked(self, compare: Compare, value: &str) -> Option<Rule> {
        Some(Rule::One(Test::Number(self, compare, Number::parse(value)?)))
    }
}

/// `iso>=800` or `iso:100..400` as a rule; none if it is not one.
pub(super) fn compared(body: &str) -> Option<Rule> {
    let lower = body.to_lowercase();
    let (key, rest) = lower.split_at_checked(lower.find(['<', '>', '=', ':'])?)?;
    let measure = Measure::named(key)?;
    let sign = |(sign, compare): &(&str, Compare)| Some((*compare, rest.strip_prefix(sign)?));
    let (compare, value) = OPERATORS.iter().find_map(sign)?;
    match value.split_once("..").filter(|_| compare == EXACTLY) {
        Some((from, to)) => {
            Some(Rule::All(vec![measure.asked(LEAST, from)?, measure.asked(MOST, to)?]))
        }
        None => measure.asked(compare, value),
    }
}
