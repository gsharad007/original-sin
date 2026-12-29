//! When a photo was taken: at a moment, or only within some days, as with an
//! old print known to be from June 1987, or from the 1980s.

use std::fmt;

use sin_core::LocalSecond;
use time::{Date, Month};

/// The first and the last of some days.
pub type Days = (Date, Date);

/// When a photo was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// At this moment.
    At(LocalSecond),
    /// On one of these days, it is not known which.
    Between(Date, Date),
}

impl When {
    /// Sometime from the first of these years to the last.
    #[must_use]
    pub fn years(first: i32, last: i32) -> Option<Self> {
        let from = Date::from_calendar_date(first, Month::January, 1).ok()?;
        let to = Date::from_calendar_date(last, Month::December, 31).ok()?;
        (from <= to).then_some(Self::Between(from, to))
    }

    /// Sometime from the first of these months to the last.
    #[must_use]
    pub fn months(first: (i32, Month), last: (i32, Month)) -> Option<Self> {
        let from = Date::from_calendar_date(first.0, first.1, 1).ok()?;
        let to = Date::from_calendar_date(last.0, last.1, last.1.length(last.0)).ok()?;
        (from <= to).then_some(Self::Between(from, to))
    }

    /// The moment, if it is known.
    #[must_use]
    pub const fn moment(self) -> Option<LocalSecond> {
        match self {
            Self::At(moment) => Some(moment),
            Self::Between(..) => None,
        }
    }

    /// The days it may have been on.
    #[must_use]
    pub fn days(self) -> Option<Days> {
        match self {
            Self::At(moment) => moment.date().map(|day| (day, day)),
            Self::Between(from, to) => Some((from, to)),
        }
    }

    /// The moment, or the start of the first day, to put photos in order by.
    #[must_use]
    pub const fn start(self) -> LocalSecond {
        match self {
            Self::At(moment) => moment,
            Self::Between(from, _) => {
                LocalSecond::from_unix(from.midnight().assume_utc().unix_timestamp())
            }
        }
    }

    /// How XMP writes it for every program: `2024-03-01T10:00:00`, or as
    /// much of that as is known: `2024-03` or `2024`. Nothing if not even
    /// the year is.
    #[must_use]
    pub fn xmp_text(self) -> Option<String> {
        if let Self::At(moment) = self {
            return Some(moment.to_string().replace(' ', "T"));
        }
        self.days().filter(|(from, to)| from.year() == to.year()).and_then(|_| self.short())
    }

    /// The days, `1983-01-01/1987-12-31`, where [`Self::xmp_text`] says less
    /// than is known.
    #[must_use]
    pub fn xmp_days(self) -> Option<String> {
        let Self::Between(from, to) = self else { return None };
        let told = self.xmp_text().and_then(|text| super::said(&text)) == Some(self);
        (!told).then(|| format!("{}/{}", iso_text(from), iso_text(to)))
    }

    /// As a file name takes it: `1987`, `1987-06` or `1980-1989`; the day
    /// alone for a moment.
    #[must_use]
    pub fn short(self) -> Option<String> {
        let (from, to) = self.days()?;
        let one_year = from.year() == to.year();
        Some(match month_of((from, to)) {
            _ if from == to => iso_text(from),
            Some((year, month)) if whole_months((from, to)) => format!("{year:04}-{month:02}"),
            _ if one_year => format!("{:04}", from.year()),
            _ => format!("{:04}-{:04}", from.year(), to.year()),
        })
    }
}

/// The day as `YYYY-MM-DD`.
#[must_use]
pub fn iso_text(day: Date) -> String {
    format!("{:04}-{:02}-{:02}", day.year(), u8::from(day.month()), day.day())
}

/// The year and month the days are all in, if they are all in one.
#[must_use]
pub fn month_of((from, to): Days) -> Option<(i32, u8)> {
    let month = |day: Date| (day.year(), u8::from(day.month()));
    (month(from) == month(to)).then(|| month(from))
}

/// The month of a day; days not known better than that stay as they are.
#[must_use]
pub fn whole_month((from, to): Days) -> Days {
    let last = from.replace_day(from.month().length(from.year()));
    let month = from.replace_day(1).ok().zip(last.ok());
    month.filter(|_| from == to).unwrap_or((from, to))
}

const fn whole_months((from, to): Days) -> bool {
    from.day() == 1 && to.day() == to.month().length(to.year())
}

fn whole_years((from, to): Days) -> bool {
    let ends = (from.month(), to.month()) == (Month::January, Month::December);
    ends && whole_months((from, to))
}

fn month_text(day: Date) -> String {
    format!("{} {}", day.month(), day.year())
}

/// The days, by the largest units that hold just them: `1987`, `June 1987`,
/// `June \u{2013} August 1987`.
#[must_use]
pub fn days_text(days: Days) -> String {
    let day_text = |day: Date| format!("{} {}", day.day(), month_text(day));
    let text = if whole_months(days) { month_text } else { day_text };
    let text = if whole_years(days) { |day: Date| day.year().to_string() } else { text };
    let (first, last) = (text(days.0), text(days.1));
    let year = format!(" {}", days.1.year());
    let short = first.strip_suffix(&year).unwrap_or(&first);
    if first == last { first } else { format!("{short} \u{2013} {last}") }
}

/// Whole years as said of them: `1987`, `1980s`, `About 1987`.
fn years_text(first: i32, last: i32) -> Option<String> {
    match last - first {
        2 => Some(format!("About {}", first + 1)),
        9 if first % 10 == 0 => Some(format!("{first}s")),
        _ => None,
    }
}

impl fmt::Display for When {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (from, to) = match self {
            Self::At(moment) => return moment.fmt(out),
            Self::Between(from, to) => (*from, *to),
        };
        let years = whole_years((from, to)).then(|| years_text(from.year(), to.year())).flatten();
        out.write_str(&years.unwrap_or_else(|| days_text((from, to))))
    }
}

#[cfg(test)]
mod tests;
