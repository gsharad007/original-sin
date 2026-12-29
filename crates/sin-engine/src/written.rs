//! Which files an earlier version of this app wrote details into, in order.
//!
//! No file is written into now. One that was kept its times, and often its
//! size, so nothing about it says that it changed. A backup reads here
//! which files to compare.

use std::fs;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_written_into_is_read_in_order_under_one_id() {
        let folder = tempfile::tempdir().expect("temp");
        assert_eq!(Written::load(folder.path()), Written::default());
        let names = ["/a.jpg", "/b\nc.jpg", "/a.jpg"].map(|name| Written::named(Path::new(name)));
        fs::write(folder.path().join(FILE), format!("0123\n{}\n", names.join("\n")))
            .expect("written");
        let written = Written::load(folder.path());
        assert_eq!(written.files(), ["/a.jpg", "/b c.jpg", "/a.jpg"]);
        assert_eq!(written.id(), "0123");
    }
}
