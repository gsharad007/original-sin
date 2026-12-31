//! Uploading copies of photos to a new Google Drive folder, made as the
//! export settings say, in the background.
//!
//! The sign-in is the one the Import tab keeps for Google Drive: the app
//! hands it to the upload, which signs in through the browser if need be.

use std::path::PathBuf;

use sin_cloud::oauth::{Client, Session};
use sin_output::export::{ExportItem, ExportOptions};

use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

#[derive(Debug)]
pub enum Msg {
    /// What reached Drive, or why nothing did.
    Uploaded(Result<Uploaded, String>),
}

/// Who uploads: the Google client set up under Import and, once signed
/// in, its session. The app fills it in.
#[derive(Clone, Debug, Default)]
pub struct Signing {
    pub client: Client,
    pub session: Option<Session>,
}

/// Two signings are alike if they use the same client and both are, or
/// neither is, signed in.
impl PartialEq for Signing {
    fn eq(&self, other: &Self) -> bool {
        self.client == other.client && self.session.is_some() == other.session.is_some()
    }
}

impl Eq for Signing {}

/// Copies to upload: which, from which library, made how, and the name of
/// the Drive folder they go in.
#[derive(Debug, PartialEq, Eq)]
pub struct Uploading {
    pub root: PathBuf,
    pub items: Vec<ExportItem>,
    /// The export settings; their folder is not used.
    pub options: ExportOptions,
    pub title: String,
    pub signing: Signing,
}

/// How an upload went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uploaded {
    /// The new folder's page in Drive.
    pub link: String,
    pub title: String,
    pub sent: usize,
    /// A line for each file that could not be sent.
    pub failed: Vec<String>,
    pub stopped: bool,
}

impl Library {
    pub(super) fn upload(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Uploaded(uploaded) => self.uploaded(uploaded),
        }
    }

    /// Uploads copies of the photo in the viewer, of the chosen photos, or
    /// of every shown photo when none is chosen.
    pub(super) fn start_upload(&mut self, root: PathBuf) -> Vec<Cmd> {
        let batch = self.taken();
        if let Some(why) = self.nothing_to("upload", &batch) {
            self.notice = Some(why);
            return Vec::new();
        }
        let items = self.export_items(&batch);
        let uploading = Uploading {
            root,
            items,
            options: self.export_options(PathBuf::new()),
            title: self.share_title(),
            signing: Signing::default(),
        };
        self.start_copies(&batch, (Kind::Upload, Cmd::Upload(Box::new(uploading))))
    }

    fn uploaded(&mut self, uploaded: Result<Uploaded, String>) -> Vec<Cmd> {
        let aside = self.finished_aside(Kind::Upload);
        match uploaded {
            Ok(uploaded) => {
                self.notice = Some(told(&uploaded) + &aside);
                let open = !uploaded.stopped && uploaded.sent > 0;
                open.then(|| Cmd::OpenPath(uploaded.link.into())).into_iter().collect()
            }
            Err(why) => {
                self.notice = Some(format!("Could not upload to Google Drive: {why}"));
                Vec::new()
            }
        }
    }
}

/// What to tell the user once an upload ends.
#[must_use]
pub(crate) fn told(uploaded: &Uploaded) -> String {
    let files = if uploaded.sent == 1 {
        "1 file".to_owned()
    } else {
        format!("{} files", text::count(uploaded.sent))
    };
    let folder = format!("the Google Drive folder \u{201c}{}\u{201d}", uploaded.title);
    if uploaded.stopped {
        return format!("Upload stopped. {files} reached {folder} before it did.");
    }
    let sent = format!("Uploaded {files} to {folder}.");
    match uploaded.failed.as_slice() {
        [] => sent,
        [only] => format!("{sent} One could not be sent: {only}"),
        [first, ..] => {
            format!("{sent} {} could not be sent, the first: {first}", uploaded.failed.len())
        }
    }
}

#[cfg(test)]
mod tests;
