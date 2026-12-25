//! What a library's own disk and folders say before anything is copied.

use std::path::{Path, PathBuf};

use sin_core::Layout;
use walkdir::WalkDir;

/// How many bytes the disk of this folder has free, if it says.
#[must_use]
pub fn free_space(folder: &Path) -> Option<u64> {
    fs4::available_space(folder).ok()
}

/// The layout the dated folders of a library follow already, if it has any.
#[must_use]
pub fn followed_layout(library: &Path) -> Option<Layout> {
    let top = folders_in(library);
    let inner: Vec<PathBuf> =
        top.iter().filter(|folder| is_year(folder)).flat_map(|folder| folders_in(folder)).collect();
    let folders = top.iter().chain(&inner);
    Layout::followed(folders.filter_map(|folder| folder.strip_prefix(library).ok()))
}

/// Folders of days and months lie only in those of years, if in any: the
/// rest of a large library is not looked through.
fn is_year(folder: &Path) -> bool {
    let name = folder.file_name().map(Path::new);
    Layout::followed(name) == Some(Layout::Year)
}

fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let entries = WalkDir::new(folder).min_depth(1).max_depth(1).into_iter().flatten();
    entries.filter(|entry| entry.file_type().is_dir()).map(walkdir::DirEntry::into_path).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_library_is_looked_at_as_deep_as_its_dates_go() {
        let library = tempfile::tempdir().expect("temp");
        assert_eq!(followed_layout(library.path()), None);
        let made = |folder: &str| fs::create_dir_all(library.path().join(folder)).expect("made");
        made("Scans/2024-05-17");
        assert_eq!(followed_layout(library.path()), None);
        made("2023-12/2023-12-24");
        assert_eq!(followed_layout(library.path()), None, "a day is only looked for in a year");
        made("2024/2024-05");
        assert_eq!(followed_layout(library.path()), Some(Layout::YearMonth));
        made("2019-10-20");
        made("2024-05-17");
        assert_eq!(followed_layout(library.path()), Some(Layout::Day));
    }

    #[test]
    fn a_disk_says_what_it_has_free() {
        let folder = tempfile::tempdir().expect("temp");
        assert!(free_space(folder.path()).is_some_and(|free| free > 0));
        assert_eq!(free_space(&folder.path().join("gone")), None);
    }
}
