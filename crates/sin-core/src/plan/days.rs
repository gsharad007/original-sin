//! The folders a library keeps its days in, whatever else they are called.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use time::Date;

use crate::facts::Facts;
use crate::layout::Layout;
use crate::named::date_at;

/// The folders of each day, such as `2024/2024-05-17 Paris`.
#[derive(Default)]
pub(super) struct Days(HashMap<Date, Vec<PathBuf>>);

impl Days {
    pub(super) fn of(library: &[Facts]) -> Self {
        let folders: HashSet<&Path> = library.iter().filter_map(|f| f.path().parent()).collect();
        let mut days = Self::default();
        for (date, folder) in folders.into_iter().filter_map(|f| Some((day_of(f)?, f))) {
            days.0.entry(date).or_default().push(folder.to_path_buf());
        }
        days
    }

    /// Where a file goes in this layout: in the folder the library has for
    /// its day already, if it has one and the layout is by days.
    pub(super) fn place(&self, layout: Layout, date: Option<Date>) -> PathBuf {
        let is_by_day = matches!(layout, Layout::Day | Layout::YearDay);
        let there = date.filter(|_| is_by_day).and_then(|date| self.0.get(&date));
        match there.map(Vec::as_slice) {
            Some([only]) => only.clone(),
            _ => layout.folder(date),
        }
    }
}

/// The day a folder is of: its name starts with one, and the folders around
/// it, if any, are of years and months.
fn day_of(folder: &Path) -> Option<Date> {
    let (date, rest) = date_at(folder.file_name()?.to_str()?)?;
    let around = folder.parent()?.to_str()?;
    let is_dated =
        around.chars().all(|letter| letter.is_ascii_digit() || "-_./\\".contains(letter));
    let is_apart = !rest.starts_with(char::is_alphanumeric);
    (is_dated && is_apart).then_some(date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::MediaKind;
    use crate::hash::ContentHash;

    fn file(path: &str) -> Facts {
        Facts::bare(path.into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]))
    }

    /// Where a photo of 17 May 2024 goes beside these.
    fn place(library: &[&str], layout: Layout) -> String {
        let library: Vec<Facts> = library.iter().map(|path| file(path)).collect();
        let date = Date::from_calendar_date(2024, time::Month::May, 17).ok();
        Days::of(&library).place(layout, date).to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn a_photo_goes_in_the_folder_there_is_for_its_day() {
        for folder in [
            "2024/2024-05-17 Paris",
            "2024-05-17_Paris",
            "2024/05/2024-05-17, Paris",
            "20240517",
            "2024/2024_05_17",
            "2024/2024-05/2024.05.17",
        ] {
            let library = [format!("{folder}/a.jpg"), format!("{folder}/b.jpg")];
            let library = library.each_ref().map(String::as_str);
            assert_eq!(place(&library, Layout::YearDay), folder);
            assert_eq!(place(&library, Layout::Day), folder);
            assert_eq!(place(&library, Layout::YearMonth), "2024/2024-05");
        }
    }

    #[test]
    fn a_photo_goes_in_no_folder_that_may_not_be_meant() {
        for folder in
            ["Trips/2024-05-17", "2024/2024-05-18 Paris", "2024/2024-05-17th", "2024/Paris"]
        {
            assert_eq!(place(&[&format!("{folder}/a.jpg")], Layout::YearDay), "2024/2024-05-17");
        }
        let two = ["2024/2024-05-17 Paris/a.jpg", "2024/2024-05-17 Work/a.jpg"];
        assert_eq!(place(&two, Layout::YearDay), "2024/2024-05-17", "either may be meant");
    }
}
