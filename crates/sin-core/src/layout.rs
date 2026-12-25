use std::path::{Path, PathBuf};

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
    /// A folder for each day, beside one another: `2024-05-17`.
    Day,
}

impl Layout {
    /// Every layout, in the order a menu shows them.
    pub const ALL: [Self; 4] = [Self::YearDay, Self::YearMonth, Self::Year, Self::Day];

    /// The folder for a file taken on `date`; `Undated` when the date is
    /// unknown.
    #[must_use]
    pub fn folder(self, date: Option<Date>) -> PathBuf {
        date.map_or_else(|| PathBuf::from("Undated"), |date| self.dated_folder(date))
    }

    fn dated_folder(self, date: Date) -> PathBuf {
        let day = date.to_string();
        let first = |length| Path::new(day.get(..length).unwrap_or(&day));
        match self {
            Self::YearDay => first(4).join(&day),
            Self::YearMonth => first(4).join(first(7)),
            Self::Year => first(4).into(),
            Self::Day => day.into(),
        }
    }

    /// The layout most of a library's folders follow, by their paths within
    /// it; none if none is dated.
    #[must_use]
    pub fn followed<'a>(folders: impl IntoIterator<Item = &'a Path>) -> Option<Self> {
        let found: Vec<Self> = folders.into_iter().filter_map(Self::shown_by).collect();
        let many = |layout: Self| found.iter().filter(|other| **other == layout).count();
        // WHY: folders of days or months stand in ones of years, which alone tell less
        let deeper =
            [Self::Day, Self::YearMonth, Self::YearDay].map(|layout| (many(layout), layout));
        let most = deeper.into_iter().filter(|(many, _)| *many > 0).max_by_key(|(many, _)| *many);
        most.map(|(_, layout)| layout).or_else(|| found.first().copied())
    }

    fn shown_by(folder: &Path) -> Option<Self> {
        let parts: Option<Vec<&str>> = folder.iter().map(|part| part.to_str()).collect();
        match parts?[..] {
            [name] => Self::of_name(name).filter(|layout| *layout != Self::YearMonth),
            [year, name] if name.starts_with(year) => Self::of_name(name)?.in_years(),
            _ => None,
        }
    }

    /// The layout with such folders in ones of years.
    const fn in_years(self) -> Option<Self> {
        match self {
            Self::Day => Some(Self::YearDay),
            Self::YearMonth => Some(self),
            _ => None,
        }
    }

    /// The layout whose innermost folders have names such as this.
    fn of_name(name: &str) -> Option<Self> {
        let layouts = [(4, Self::Year), (7, Self::YearMonth), (10, Self::Day)];
        layouts.into_iter().find(|(length, _)| is_dated(name, *length)).map(|(_, layout)| layout)
    }
}

/// Whether the name is this much of a date such as `2024-05-17`.
fn is_dated(name: &str, length: usize) -> bool {
    let fits = |(at, byte): (usize, u8)| match at {
        4 | 7 => byte == b'-',
        _ => byte.is_ascii_digit(),
    };
    name.len() == length && name.bytes().enumerate().all(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn followed(folders: &[&str]) -> Option<Layout> {
        Layout::followed(folders.iter().map(Path::new))
    }

    #[test]
    fn a_library_shows_which_layout_it_follows() {
        assert_eq!(followed(&["2019-10-20", "2024-05-17", "Scans", "2024"]), Some(Layout::Day));
        assert_eq!(followed(&["2024", "2024/2024-05-17"]), Some(Layout::YearDay));
        assert_eq!(followed(&["2024", "2024/2024-05"]), Some(Layout::YearMonth));
        assert_eq!(followed(&["2023", "2024", "2024/Paris"]), Some(Layout::Year));
        assert_eq!(
            followed(&["2024-05-17", "2024/2024-05", "2023/2023-05"]),
            Some(Layout::YearMonth)
        );
    }

    #[test]
    fn folders_that_are_not_dates_show_none() {
        assert_eq!(followed(&[]), None);
        assert_eq!(
            followed(&["Paris", "2024-05-17 Paris", "2024_05_17", "20240517", "202", ""]),
            None
        );
        assert_eq!(
            followed(&["2023/2024-05-17", "Trips/2024-05-17", "2024/2024-05/2024-05-17"]),
            None
        );
        assert_eq!(followed(&["2024x05-17", "2024-05x17", "2024-0a-17"]), None);
    }

    #[test]
    fn each_layouts_folder_is_known_as_its_own() {
        let date = Date::from_calendar_date(2024, time::Month::May, 7).ok();
        for layout in Layout::ALL {
            assert_eq!(Layout::followed([layout.folder(date).as_path()]), Some(layout));
        }
    }
}
