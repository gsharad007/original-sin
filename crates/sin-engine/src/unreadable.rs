use std::path::PathBuf;

/// A file that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    /// Where it is.
    pub path: PathBuf,
    /// What went wrong.
    pub reason: String,
}

impl Unreadable {
    /// A file at `path` that failed for `reason`.
    pub fn new(path: impl Into<PathBuf>, reason: &impl ToString) -> Self {
        Self { path: as_known(path.into()), reason: reason.to_string() }
    }
}

/// The path as people write it: Windows puts `\\?\` before one that was
/// looked up.
fn as_known(path: PathBuf) -> PathBuf {
    let long = path.to_str().and_then(|text| text.strip_prefix(r"\\?\"));
    let known = long.map(|text| {
        text.strip_prefix(r"UNC\").map_or_else(|| text.into(), |share| format!(r"\\{share}").into())
    });
    known.unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_as_people_know_it() {
        let named = |path: &str| Unreadable::new(path, &"it is empty").path;
        assert_eq!(named(r"\\?\D:\Pictures\a.jpg"), PathBuf::from(r"D:\Pictures\a.jpg"));
        assert_eq!(named(r"\\?\UNC\nas\photos\a.jpg"), PathBuf::from(r"\\nas\photos\a.jpg"));
        assert_eq!(named("/photos/a.jpg"), PathBuf::from("/photos/a.jpg"));
    }
}
