use std::path::PathBuf;

use time::Date;

/// How copied files are put into dated folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Layout {
    /// A folder for each year, and in it one for each day: `2024/2024-05-17`.
    #[default]
    YearDay,
    /// A folder for each year, and in it one for each month: `2024/2024-05`.
    YearMonth,
    /// A folder for each year: `2024`.
    Year,
}

impl Layout {
    /// Every layout, in the order a menu shows them.
    pub const ALL: [Self; 3] = [Self::YearDay, Self::YearMonth, Self::Year];

    /// The folder for a file taken on `date`; `Undated` when the date is
    /// unknown.
    #[must_use]
    pub fn folder(self, date: Option<Date>) -> PathBuf {
        date.map_or_else(|| PathBuf::from("Undated"), |date| self.dated_folder(date))
    }

    fn dated_folder(self, date: Date) -> PathBuf {
        let year = format!("{:04}", date.year());
        let month = format!("{year}-{:02}", u8::from(date.month()));
        match self {
            Self::YearDay => [year, format!("{month}-{:02}", date.day())].iter().collect(),
            Self::YearMonth => [year, month].iter().collect(),
            Self::Year => PathBuf::from(year),
        }
    }
}
