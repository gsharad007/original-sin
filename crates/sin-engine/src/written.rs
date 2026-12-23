//! Which files this app wrote details into, in order.
//!
//! Such a file keeps its times, and often its size, so nothing about it
//! says that it changed. A backup reads here which files to compare.

use std::fs;
use std::hash::{BuildHasher as _, Hasher as _};
use std::io::Write as _;
use std::path::Path;

const FILE: &str = "written.txt";

/// The files written into since the record began.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    id: String,
    files: Vec<String>,
}

impl Written {
    /// The record kept in the scan cache `folder`; empty if there is none.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let text = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        let mut lines = text.lines().map(str::to_owned);
        Self { id: lines.next().unwrap_or_default(), files: lines.collect() }
    }

    /// What tells this record from another computer's.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Each time a file was written into, the first first: the file, as
    /// [`Written::named`] names it.
    #[must_use]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// A file as the record names it, on one line and with `/` between
    /// folders on every system.
    #[must_use]
    pub fn named(path: &Path) -> String {
        path.to_string_lossy().replace(['\n', '\r'], " ").replace('\\', "/")
    }

    /// Notes that `path` is about to be written into.
    ///
    /// # Errors
    ///
    /// Fails when the cache folder or its file cannot be written.
    pub fn note(folder: &Path, path: &Path) -> std::io::Result<()> {
        fs::create_dir_all(folder)?;
        let mut file = fs::OpenOptions::new().create(true).append(true).open(folder.join(FILE))?;
        let start =
            if file.metadata()?.len() == 0 { format!("{}\n", new_id()) } else { String::new() };
        file.write_all(format!("{start}{}\n", Self::named(path)).as_bytes())
    }
}

/// A number no other record has, near enough.
fn new_id() -> String {
    format!("{:016x}", std::hash::RandomState::new().build_hasher().finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_written_into_is_kept_in_order_under_one_id() {
        let folder = tempfile::tempdir().expect("temp");
        let cache = folder.path().join("scans");
        assert_eq!(Written::load(&cache), Written::default());
        for name in ["/a.jpg", "/b\nc.jpg", "/a.jpg"] {
            Written::note(&cache, Path::new(name)).expect("noted");
        }
        let written = Written::load(&cache);
        assert_eq!(written.files(), ["/a.jpg", "/b c.jpg", "/a.jpg"]);
        assert_eq!(written.id().len(), 16);
        let other = folder.path().join("other");
        Written::note(&other, Path::new("/a.jpg")).expect("noted");
        assert_ne!(Written::load(&other).id(), written.id());
    }
}
