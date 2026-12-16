use std::fmt;

use time::macros::format_description;
use time::{Date, OffsetDateTime, PrimitiveDateTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalSecond(i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcSecond(i64);

impl LocalSecond {
    #[must_use]
    pub fn parse_exif(text: &str) -> Option<Self> {
        let format = format_description!("[year]:[month]:[day] [hour]:[minute]:[second]");
        let parsed = PrimitiveDateTime::parse(text.trim_end_matches('\0').trim(), format).ok()?;
        Some(Self(parsed.assume_utc().unix_timestamp()))
    }

    #[must_use]
    pub const fn from_unix(seconds: i64) -> Self {
        Self(seconds)
    }

    #[must_use]
    pub const fn unix(self) -> i64 {
        self.0
    }

    #[must_use]
    pub fn date(self) -> Option<Date> {
        date_of(self.0)
    }
}

impl UtcSecond {
    #[must_use]
    pub fn from_civil(year: i32, month: u8, day: u8, time: (u8, u8, u8)) -> Option<Self> {
        let date = Date::from_calendar_date(year, month.try_into().ok()?, day).ok()?;
        let at = date.with_hms(time.0, time.1, time.2).ok()?;
        Some(Self(at.assume_utc().unix_timestamp()))
    }

    #[must_use]
    pub fn exif_text(self) -> Option<String> {
        let format = format_description!("[year]:[month]:[day] [hour]:[minute]:[second]");
        OffsetDateTime::from_unix_timestamp(self.0).ok()?.format(format).ok()
    }

    #[must_use]
    pub const fn from_unix(seconds: i64) -> Self {
        Self(seconds)
    }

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
