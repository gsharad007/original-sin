//! Writing what the user says about photos into the photos themselves, as
//! well as into their sidecars, when the user asks for it.

use std::path::{Path, PathBuf};

use sin_catalog::Meta;
use sin_core::ContentHash;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// The kinds of photo whose details can be written into the file.
const WRITABLE: [&str; 3] = ["jpg", "jpeg", "png"];

/// Where what the user says about a photo is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Details {
    /// In sidecars only.
    #[default]
    InSidecars,
    /// In sidecars, and in JPEG and PNG photos as well.
    AlsoInPhotos,
}

impl Details {
    /// `AlsoInPhotos` if `on`.
    pub const fn also_in_photos(on: bool) -> Self {
        if on { Self::AlsoInPhotos } else { Self::InSidecars }
    }

    pub const fn in_photos(self) -> bool {
        matches!(self, Self::AlsoInPhotos)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Write into the photos from now on, or stop.
    Switch(bool),
    /// Write the chosen photos' details into them now.
    Chosen,
}

/// Photos to write into: each where it is, the hash the library knows it
/// by, and its details.
pub type Items = Vec<(PathBuf, ContentHash, Meta)>;

impl Library {
    pub(super) fn writeback(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Switch(on) => {
                self.write_back = Details::also_in_photos(on);
                Vec::new()
            }
            Msg::Chosen => {
                let commands = self.write_into(&self.targets());
                if commands.is_empty() {
                    self.notice = Some("Only JPEG and PNG photos can hold their details.".into());
                }
                commands
            }
        }
    }

    /// Asks for the details of those of `photos` that can hold them to be
    /// written into them. A virtual copy's stay in its own sidecar, as the
    /// file is its photo's.
    pub(crate) fn write_into(&mut self, photos: &[usize]) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let entries = photos.iter().filter_map(|&at| self.catalog.get(at));
        let items: Items = entries
            .filter(|entry| !entry.is_copy() && writable(entry.path()))
            .map(|entry| (entry.path().to_path_buf(), entry.facts.content, entry.meta.clone()))
            .collect();
        if items.is_empty() {
            return Vec::new();
        }
        self.tasks.add(Kind::Save, items.len());
        vec![Cmd::WriteInto { root, items }]
    }
}

fn writable(path: &Path) -> bool {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    extension.is_some_and(|extension| WRITABLE.contains(&extension.as_str()))
}

#[cfg(test)]
mod tests;
