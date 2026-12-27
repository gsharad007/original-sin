//! How much of a folder was known from an earlier scan.

use std::path::{Path, PathBuf};

use sin_core::Facts;

/// How much of a folder was known from earlier.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reuse {
    /// How many files are as they were, and so were not read again.
    pub kept: usize,
    /// How many files were read.
    pub read: usize,
    /// The files that hold something else than before though their size and
    /// time are the same: only reading every file again finds these.
    pub altered: Vec<PathBuf>,
}

impl Reuse {
    pub(super) fn take(&mut self, facts: &Facts, how: How) {
        self.kept += usize::from(how == How::Kept);
        self.read += usize::from(how != How::Kept);
        self.altered.extend((how == How::Altered).then(|| facts.path.clone()));
    }

    /// The same with the files' paths under `folder`.
    #[must_use]
    pub fn within(self, folder: &Path) -> Self {
        let altered = self.altered.iter().map(|path| folder.join(path)).collect();
        Self { altered, ..self }
    }

    /// With what is known of another folder.
    #[must_use]
    pub fn with(mut self, other: Self) -> Self {
        self.altered.extend(other.altered);
        Self { kept: self.kept + other.kept, read: self.read + other.read, ..self }
    }
}

/// How the facts of a file came to be known.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum How {
    /// From an earlier scan.
    Kept,
    /// By reading it.
    Read,
    /// By reading it, and an earlier scan of it says otherwise.
    Altered,
}
