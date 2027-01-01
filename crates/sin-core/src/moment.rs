use std::fmt;

use time::macros::format_description;
use time::{Date, OffsetDateTime, PrimitiveDateTime};

/// A time by the clock of the place a photo was taken, kept as seconds since
/// 1970 as if that clock were universal time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalSecond(i64);

/// A universal time, in seconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcSecond(i64);

/// How far into its second a photo was taken, in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fraction(u16);

impl Fraction {
    /// The fraction written in Exif's digits after the point (`5` is half a
    /// second); none if the text is not digits.
    #[must_use]
    pub fn parse_exif(text: &str) -> Option<Self> {
        let digits = text.trim_end_matches('\0').trim();
        let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        let thousandths: String = digits.chars().chain("00".chars()).take(3).collect();
        is_number.then(|| thousandths.parse().ok()).flatten().map(Self)
    }

    /// The fraction of this many thousandths.
    #[must_use]
    pub const fn from_thousandths(thousandths: u16) -> Self {
        Self(thousandths)
    }

    /// The thousandths of a second.
    #[must_use]
    pub const fn thousandths(self) -> u16 {
        self.0
    }

    /// Whether two photos of one second could be one shot: true unless both
    /// say when in it they were taken and differ.
    #[must_use]
    pub fn is_compatible(lhs: Option<Self>, rhs: Option<Self>) -> bool {
        lhs.zip(rhs).is_none_or(|(lhs, rhs)| lhs == rhs)
    }
}

impl LocalSecond {
    /// The time written in Exif's `YYYY:MM:DD HH:MM:SS`; none if the text is
    /// not one.
    #[must_use]
    pub fn parse_exif(text: &str) -> Option<Self> {
        let format = format_description!("[year]:[month]:[day] [hour]:[minute]:[second]");
        let parsed = PrimitiveDateTime::parse(text.trim_end_matches('\0').trim(), format).ok()?;
        Some(Self(parsed.assume_utc().unix_timestamp()))
    }

    /// The time this many seconds after 1970 by the local clock.
    #[must_use]
    pub const fn from_unix(seconds: i64) -> Self {
        Self(seconds)
    }

    /// The seconds since 1970 by the local clock.
    #[must_use]
    pub const fn unix(self) -> i64 {
        self.0
    }

    /// The day of this time; none if it is out of range.
    #[must_use]
    pub fn date(self) -> Option<Date> {
        date_of(self.0)
    }

    /// The year of this time; none if it is out of range.
    #[must_use]
    pub fn year(self) -> Option<i32> {
        self.date().map(Date::year)
    }
}

impl UtcSecond {
    /// The universal time of this date and hour, minute and second; none if
    /// they are not a real time.
    #[must_use]
    pub fn from_civil(year: i32, month: u8, day: u8, time: (u8, u8, u8)) -> Option<Self> {
        let date = Date::from_calendar_date(year, month.try_into().ok()?, day).ok()?;
        let at = date.with_hms(time.0, time.1, time.2).ok()?;
        Some(Self(at.assume_utc().unix_timestamp()))
    }

    /// The time written as Exif writes one, `YYYY:MM:DD HH:MM:SS`; none if it
    /// is out of range.
    #[must_use]
    pub fn exif_text(self) -> Option<String> {
        let format = format_description!("[year]:[month]:[day] [hour]:[minute]:[second]");
        OffsetDateTime::from_unix_timestamp(self.0).ok()?.format(format).ok()
    }

    /// The time this many seconds after 1970.
    #[must_use]
    pub const fn from_unix(seconds: i64) -> Self {
        Self(seconds)
    }

    /// The seconds since 1970.
    #[must_use]
    pub const fn unix(self) -> i64 {
        self.0
    }

    pub(crate) fn date(self) -> Option<Date> {
        date_of(self.0)
    }
}

fn date_of(seconds: i64) -> Option<Date> {
    OffsetDateTime::from_unix_timestamp(seconds).ok().map(OffsetDateTime::date)
}

impl fmt::Display for LocalSecond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let format = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
        let text = OffsetDateTime::from_unix_timestamp(self.0)
            .ok()
            .and_then(|moment| moment.format(format).ok())
            .ok_or(fmt::Error)?;
        f.write_str(&text)
    }
}
