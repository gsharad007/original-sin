//! Camera settings and the histogram of the photo in the info panel, read
//! from its file only when asked for.

use std::path::PathBuf;

use sin_catalog::Develop;
use sin_core::MediaKind;
use sin_library::picture::Histogram;

use super::{Cmd, Library};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub path: PathBuf,
    /// The edits the histogram was drawn with.
    pub develop: Develop,
    pub fields: Vec<(String, String)>,
    pub histogram: Option<Histogram>,
}

impl Library {
    /// Asks for the details of a photo once; videos are not read.
    pub(super) fn want_details(&mut self, at: usize) -> Vec<Cmd> {
        let Some(entry) = self.catalog.get(at).filter(|e| e.facts.kind == MediaKind::Photo) else {
            return Vec::new();
        };
        let wanted = (entry.path().to_path_buf(), entry.meta.develop.clone());
        let known =
            self.details.as_ref().is_some_and(|d| (&d.path, &d.develop) == (&wanted.0, &wanted.1));
        if known || self.asked_details.as_ref() == Some(&wanted) {
            return Vec::new();
        }
        let Some(root) = self.root.clone() else { return Vec::new() };
        self.asked_details = Some(wanted.clone());
        let (path, develop) = wanted;
        vec![Cmd::Details { root, path, content: entry.facts.content, develop }]
    }

    pub(super) fn took_details(&mut self, details: Details) {
        if self.asked_details.as_ref().is_some_and(|(path, _)| *path == details.path) {
            self.asked_details = None;
            self.details = Some(details);
        }
    }

    /// The details of the current photo, once they have arrived. The
    /// histogram may still be of the photo before its latest edit.
    pub fn current_details(&self) -> Option<&Details> {
        let path = self.current().and_then(|at| self.catalog.get(at))?.path();
        self.details.as_ref().filter(|d| d.path == path)
    }

    /// Whether the details shown are of the photo as it is now.
    pub fn details_are_fresh(&self) -> bool {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        let details = self.current_details();
        entry.zip(details).is_some_and(|(e, d)| e.meta.develop == d.develop)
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
        assert_eq!(library.tool(Msg::WantDetails(at)), Vec::<Cmd>::new());
        let blank = Develop::default();
        let stray = Details {
            path: "other.jpg".into(),
            develop: blank.clone(),
            fields: vec![],
            histogram: None,
        };
        drop(library.tool(Msg::Details(Box::new(stray))));
        assert!(library.current_details().is_none());
        let fields = vec![("ISO".into(), "100".into())];
        let found = Details { path, develop: blank, fields, histogram: None };
        drop(library.tool(Msg::Details(Box::new(found))));
        assert_eq!(library.current_details().map(|d| d.fields.len()), Some(1));
        assert_eq!(library.tool(Msg::WantDetails(at)), Vec::<Cmd>::new());
        assert_eq!(library.tool(Msg::WantDetails(99)), Vec::<Cmd>::new());
    }

    #[test]
    fn an_edit_asks_for_a_fresh_histogram() {
        let mut library = library(&["a.jpg"]);
        let at = library.current().expect("focus");
        let path = library.catalog.get(at).expect("entry").path().to_path_buf();
        drop(library.tool(Msg::WantDetails(at)));
        let found = Details { path, develop: Develop::default(), fields: vec![], histogram: None };
        drop(library.tool(Msg::Details(Box::new(found))));
        assert!(library.details_are_fresh());
        let grey = sin_catalog::Edit::Develop(sin_catalog::Adjust::Saturation(-100));
        drop(library.edit(crate::app::library::edit::Msg::Apply(grey)));
        assert!(!library.details_are_fresh() && library.current_details().is_some());
        assert!(matches!(&library.tool(Msg::WantDetails(at))[..], [Cmd::Details { .. }]));
    }
}
