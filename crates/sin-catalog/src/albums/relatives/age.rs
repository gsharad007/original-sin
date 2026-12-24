//! How old someone is on a photo.

use time::Date;

use super::Albums;
use crate::when::{Days, said};

/// Whole months from one day to another; below none if it comes before.
fn months_between(from: Date, to: Date) -> i32 {
    let months = |day: Date| day.year() * 12 + i32::from(u8::from(day.month()));
    months(to) - months(from) - i32::from(to.day() < from.day())
}

/// An age between these many months: `8 months`, `7` or `about 7`.
fn age_text((least, most): (i32, i32)) -> Option<String> {
    let years = most / 12;
    Some(match () {
        () if most < 0 => return None,
        () if least == most && years < 2 => format!("{most} months"),
        () if least.div_euclid(12) == years => years.to_string(),
        () => format!("about {}", (least.max(0) + most) / 24),
    })
}

impl Albums {
    /// The days the person of this name, in any case, may have been born on.
    pub(crate) fn born(&self, name: &str) -> Option<Days> {
        let mut people = self.people.iter();
        let (_, someone) = people.find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        said(someone.born.as_deref()?)?.days()
    }

    /// How old the person of this name was on one of these days: `8 months`,
    /// `7`, or `about 7` where the birthday or the day is not known.
    #[must_use]
    pub fn age(&self, name: &str, (from, to): Days) -> Option<String> {
        let (first, last) = self.born(name)?;
        age_text((months_between(last, from), months_between(first, to)))
    }
}
