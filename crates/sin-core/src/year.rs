//! The folders Google Photos puts the photos of each year in.

use std::path::Path;

/// The words before the year, in the languages they are known in.
const WORDS: [&str; 9] = [
    "Photos from ",
    "Photos de ",
    "Fotos von ",
    "Fotos aus ",
    "Fotos de ",
    "Fotos del ",
    "Foto del ",
    "Foto's uit ",
    "Foton fr\u{e5}n ",
];

/// The year whose photos Google keeps in a folder of this name; none if it
/// is of something else.
#[must_use]
pub fn year_of(folder: &str) -> Option<i32> {
    let year = WORDS.iter().find_map(|words| folder.strip_prefix(words))?;
    let is_year = year.len() == 4 && year.bytes().all(|digit| digit.is_ascii_digit());
    is_year.then(|| year.parse().ok())?
}

/// The year of the folder a Takeout's file is in, if that is one of a year.
#[must_use]
pub fn year_around(file: &Path) -> Option<i32> {
    file.parent()?.iter().rev().find_map(|folder| year_of(folder.to_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_a_year_is_known_in_each_language() {
        for words in WORDS {
            assert_eq!(year_of(&format!("{words}2019")), Some(2019));
        }
        for other in ["Photos from Paris", "Photos from 20199", "Photos from 201", "2019", ""] {
            assert_eq!(year_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_file_is_of_the_year_of_a_folder_around_it() {
        let year = |file: &str| year_around(Path::new(file));
        assert_eq!(year("a.zip/Takeout/Google Photos/Fotos von 2019/a.jpg"), Some(2019));
        assert_eq!((year("Trip/a.jpg"), year("Photos from 2019")), (None, None));
    }
}
