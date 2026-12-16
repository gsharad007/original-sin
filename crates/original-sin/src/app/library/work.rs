//! Starting work on the photos still to be worked out, and telling how
//! the making of a video went.

use std::path::PathBuf;

use sin_catalog::Entry;
use sin_core::ContentHash;

use super::{Cmd, Library};
use crate::app::tasks::Kind;

/// Where each photo is and what it holds.
pub(super) type Photos = Vec<(PathBuf, ContentHash)>;

impl Library {
    /// The library's folder and the photos `needs` picks out; none, saying
    /// `done`, when there are none left.
    pub(super) fn unworked(
        &mut self,
        needs: impl Fn(&Self, &Entry) -> bool,
        done: &str,
    ) -> Option<(PathBuf, Photos)> {
        let root = self.root.clone()?;
        let wanted = self.catalog.files().filter(|entry| needs(self, entry));
        let photos: Photos = wanted.map(|e| (e.path().to_path_buf(), e.facts.content)).collect();
        if photos.is_empty() {
            self.notice = Some(done.to_owned());
            return None;
        }
        Some((root, photos))
    }

    /// Tells where the `what` of `kind` was saved and reads the library
    /// again to show it, or says why it was not made.
    pub(super) fn made_video(
        &mut self,
        (kind, what): (Kind, &str),
        made: Result<PathBuf, String>,
    ) -> Vec<Cmd> {
        self.tasks.finish(kind);
        match made {
            Ok(path) => {
                let root = self.root.as_deref();
                let shown = root.and_then(|root| path.strip_prefix(root).ok()).unwrap_or(&path);
                self.notice = Some(format!("Saved the {what} as {}.", shown.display()));
                self.read_again()
            }
            Err(why) => {
                self.notice = Some(why);
                Vec::new()
            }
        }
    }
}
