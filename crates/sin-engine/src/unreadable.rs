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
        Self { path: path.into(), reason: reason.to_string() }
    }
}
