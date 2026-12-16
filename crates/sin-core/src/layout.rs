use std::path::PathBuf;

use time::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    YearDay,
    YearMonth,
    Year,
}

impl Layout {
    pub const ALL: [Self; 3] = [Self::YearDay, Self::YearMonth, Self::Year];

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
