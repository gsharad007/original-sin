//! How a file this app made came to be: the originals it was made from and
//! everything done to them, so it can be made again.
//!
//! Originals are never changed. Each copy, collage, panorama or video says
//! in its own details, or in the sidecar beside it, which files it was made
//! from, by name and by the hash of their bytes, and with which edits and
//! settings.

use std::fmt::Display;
use std::path::Path;
use std::str::FromStr;

use sin_core::ContentHash;

use crate::develop::Develop;
use crate::meta::Rotation;

/// The program that made a file, and its version.
const APP: &str = concat!("Original Sin ", env!("CARGO_PKG_VERSION"));

/// Settings by name, such as `Quality` and `90`.
pub type Settings = Vec<(String, String)>;

/// How a file was made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Making {
    /// What it is, such as `copy` or `panorama`.
    pub what: String,
    /// The program that made it, and its version.
    pub app: String,
    /// The settings it was made with.
    pub settings: Settings,
    /// The files it was made from, in the order they were used.
    pub originals: Vec<Original>,
    /// Whether part of what was said of them cannot be read any more, so
    /// that they do not make the same file.
    pub damaged: bool,
}

/// A file another was made from, and what was done to it on the way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Original {
    /// Its file name. Its folders are left out, as a copy may go anywhere.
    pub name: String,
    /// The hash of its bytes, which finds it whatever it is called now.
    pub content: ContentHash,
    /// How it was turned.
    pub rotation: Rotation,
    /// The edits made.
    pub develop: Develop,
    /// What else was set for this one alone.
    pub settings: Settings,
}

/// The settings and this one.
fn set(mut settings: Settings, name: &str, value: &dyn Display) -> Settings {
    settings.push((name.to_owned(), value.to_string()));
    settings
}

/// The setting of this name as it was written, if it was set.
fn text<'a>(settings: &'a Settings, name: &str) -> Option<&'a str> {
    settings.iter().find(|(set, _)| set == name).map(|(_, value)| value.as_str())
}

impl Making {
    /// Something this app makes now from these files.
    #[must_use]
    pub fn new(what: &str, originals: Vec<Original>) -> Self {
        let (what, app) = (what.to_owned(), APP.to_owned());
        Self { what, app, settings: Vec::new(), originals, damaged: false }
    }

    /// The same, made with this setting too. The name is a word that no
    /// edit goes by.
    #[must_use]
    pub fn with(mut self, name: &str, value: &dyn Display) -> Self {
        self.settings = set(self.settings, name, value);
        self
    }

    /// The setting of this name as it was written, if it was set.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        text(&self.settings, name)
    }

    /// What the setting of this name was written from, if it was set and
    /// reads back as such.
    #[must_use]
    pub fn value<T: FromStr>(&self, name: &str) -> Option<T> {
        self.text(name)?.parse().ok()
    }

    /// Whether this version of the app made it, which makes it again just
    /// as it was.
    #[must_use]
    pub fn is_this_version(&self) -> bool {
        self.app == APP
    }

    /// What it was made from, in a line: the first few names, and how many
    /// more there are.
    #[must_use]
    pub fn summary(&self) -> String {
        const SHOWN: usize = 3;
        let names: Vec<&str> =
            self.originals.iter().take(SHOWN).map(|one| one.name.as_str()).collect();
        let more = self.originals.len().saturating_sub(SHOWN);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        format!("{}{more}", names.join(", "))
    }
}

impl Original {
    /// The file at `path`, turned and edited like this.
    #[must_use]
    pub fn new(
        path: &Path,
        content: ContentHash,
        (rotation, develop): (Rotation, Develop),
    ) -> Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Self { name, content, rotation, develop, settings: Vec::new() }
    }

    /// The file at `path` as it is.
    #[must_use]
    pub fn whole(path: &Path, content: ContentHash) -> Self {
        Self::new(path, content, Default::default())
    }

    /// The same, with this set for it alone. The name is a word that no
    /// edit goes by.
    #[must_use]
    pub fn with(mut self, name: &str, value: &dyn Display) -> Self {
        self.settings = set(self.settings, name, value);
        self
    }

    /// The setting of this name as it was written, if it was set for this
    /// one.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        text(&self.settings, name)
    }
}
