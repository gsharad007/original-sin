use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub path: PathBuf,
    pub reason: String,
}

impl Unreadable {
    pub fn new(path: impl Into<PathBuf>, reason: &impl ToString) -> Self {
        Self { path: path.into(), reason: reason.to_string() }
    }
}
