//! Camera settings and the histogram of the photo in the info panel, read
//! from its file only when asked for.

use std::path::PathBuf;

use sin_core::MediaKind;
use sin_library::picture::Histogram;

use super::{Cmd, Library};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub path: PathBuf,
    pub fields: Vec<(String, String)>,
    pub histogram: Option<Histogram>,
}

impl Library {
    /// Asks for the details of a photo once; videos are not read.
    pub(super) fn want_details(&mut self, at: usize) -> Vec<Cmd> {
        let Some(entry) = self.catalog.get(at).filter(|e| e.facts.kind == MediaKind::Photo) else {
            return Vec::new();
        };
        let path = entry.path().to_path_buf();
        let known = self.details.as_ref().is_some_and(|d| d.path == path);
        if known || self.asked_details.as_ref() == Some(&path) {
            return Vec::new();
        }
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.asked_details = Some(path.clone());
        vec![Cmd::Details { root, path, content: entry.facts.content }]
    }

    pub(super) fn took_details(&mut self, details: Details) {
        if self.asked_details.as_ref() == Some(&details.path) {
            self.asked_details = None;
            self.details = Some(details);
        }
    }

    /// The details of the current photo, once they have arrived.
    pub fn current_details(&self) -> Option<&Details> {
        let path = self.current().and_then(|at| self.catalog.get(at))?.path();
        self.details.as_ref().filter(|d| d.path == path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;
    use crate::app::library::tools::Msg;

    #[test]
    fn details_are_asked_for_once_and_kept_for_the_current_photo() {
        let mut library = library(&["a.jpg", "b.jpg"]);
        let at = library.current().expect("focus");
        let path = library.catalog.get(at).expect("entry").path().to_path_buf();
        assert!(matches!(&library.tool(Msg::WantDetails(at))[..], [Cmd::Details { .. }]));
        assert!(library.tool(Msg::WantDetails(at)).is_empty());
        let stray = Details { path: "other.jpg".into(), fields: vec![], histogram: None };
        drop(library.tool(Msg::Details(Box::new(stray))));
        assert!(library.current_details().is_none());
        let found = Details { path, fields: vec![("ISO".into(), "100".into())], histogram: None };
        drop(library.tool(Msg::Details(Box::new(found))));
        assert_eq!(library.current_details().map(|d| d.fields.len()), Some(1));
        assert!(library.tool(Msg::WantDetails(at)).is_empty());
        assert!(library.tool(Msg::WantDetails(99)).is_empty());
    }
}
