//! Copying photos out of a Google Drive folder into a staging folder, which
//! then becomes the import source, so Drive photos are judged like any other.

use std::path::PathBuf;

use sin_cloud::drive::{Fetched, RemoteFile, folder_id};
use sin_cloud::oauth::{Client, Session};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    SigningIn,
    Listing,
    Listed(Vec<RemoteFile>),
    Downloading {
        done: usize,
        total: usize,
        failed: usize,
    },
    /// What came into the folder, and what did not and why.
    Done {
        saved: usize,
        already: usize,
        failed: Vec<String>,
        folder: PathBuf,
    },
    Failed(String),
}

#[derive(Debug)]
pub struct Drive {
    pub client: Client,
    pub session: Option<Session>,
    pub account: Option<String>,
    pub link: String,
    pub stage: Stage,
    /// The folder last listed.
    asked: Option<String>,
    /// The work under way was asked to stop.
    stopping: bool,
}

impl Default for Drive {
    fn default() -> Self {
        Self {
            client: Client::default(),
            session: None,
            account: None,
            link: String::new(),
            stage: Stage::Idle,
            asked: None,
            stopping: false,
        }
    }
}

#[derive(Debug)]
pub enum Msg {
    ClientId(String),
    ClientSecret(String),
    Link(String),
    SignIn,
    SignedIn(Result<(Session, String), String>),
    SignOut,
    List,
    Listed(Result<(Session, Vec<RemoteFile>), String>),
    Download,
    Fetched(usize, Box<Fetched>),
    Downloaded(Result<(Session, Vec<Fetched>, PathBuf), String>),
    Cancel,
}

#[derive(Debug)]
#[must_use]
pub enum Cmd {
    SignIn(Client),
    List { session: Session, folder: String },
    Download { session: Session, files: Vec<RemoteFile>, folder: String, account: String },
    Cancel,
}

/// What finishing a download asks of the rest of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    UseSource(PathBuf),
}

impl Drive {
    pub fn on(&mut self, msg: Msg) -> (Vec<Cmd>, Effect) {
        match msg {
            Msg::Downloaded(result) => (Vec::new(), self.downloaded(result)),
            Msg::Fetched(done, fetched) => {
                self.fetched(done, &fetched);
                (Vec::new(), Effect::None)
            }
            other => (self.command(other), Effect::None),
        }
    }

    #[must_use]
    pub const fn is_busy(&self) -> bool {
        matches!(self.stage, Stage::SigningIn | Stage::Listing | Stage::Downloading { .. })
    }

    #[must_use]
    pub fn folder(&self) -> Option<String> {
        folder_id(&self.link)
    }

    fn command(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::SignIn if self.client.is_set() && !self.is_busy() => self.sign_in(),
            Msg::List => self.list(),
            Msg::Download => self.download(),
            Msg::Cancel => self.stop(),
            Msg::SignOut => self.sign_out(),
            other => {
                self.settle(other);
                Vec::new()
            }
        }
    }

    /// Shows that this work has begun.
    fn begin(&mut self, stage: Stage) {
        (self.stage, self.stopping) = (stage, false);
    }

    /// Stops the work under way, if any.
    fn stop(&mut self) -> Vec<Cmd> {
        self.stopping = self.is_busy();
        if self.stopping { vec![Cmd::Cancel] } else { Vec::new() }
    }

    fn sign_out(&mut self) -> Vec<Cmd> {
        let commands = self.stop();
        let (client, link) = (self.client.clone(), self.link.clone());
        *self = Self { client, link, ..Self::default() };
        commands
    }

    /// Where work that failed leaves the panel: ready for more if it was
    /// asked to stop.
    fn ended(&mut self, why: String) -> Stage {
        if std::mem::take(&mut self.stopping) { Stage::Idle } else { Stage::Failed(why) }
    }

    /// What is typed, signing in, and the files listed.
    fn settle(&mut self, msg: Msg) {
        match msg {
            Msg::ClientId(id) => self.client.id = id,
            Msg::ClientSecret(secret) => self.client.secret = secret,
            Msg::Link(link) => self.relink(link),
            Msg::SignedIn(result) => self.signed_in(result),
            // WHY: after signing out nobody waits for them
            Msg::Listed(result) if self.stage == Stage::Listing => self.listed(result),
            _ => {}
        }
    }

    /// Another folder's photos have to be found before they are downloaded.
    fn relink(&mut self, link: String) {
        self.link = link;
        if matches!(self.stage, Stage::Listed(_)) && self.asked != self.folder() {
            self.stage = Stage::Idle;
        }
    }

    /// Photos found, unless the link has been changed since they were asked
    /// for.
    fn found(&self, files: Vec<RemoteFile>) -> Stage {
        if self.asked == self.folder() { Stage::Listed(files) } else { Stage::Idle }
    }

    fn sign_in(&mut self) -> Vec<Cmd> {
        self.begin(Stage::SigningIn);
        vec![Cmd::SignIn(self.client.clone())]
    }

    fn signed_in(&mut self, result: Result<(Session, String), String>) {
        match result {
            Ok((session, account)) => {
                self.session = Some(session);
                self.account = Some(account);
                self.stage = Stage::Idle;
            }
            Err(why) => self.stage = self.ended(why),
        }
    }

    fn list(&mut self) -> Vec<Cmd> {
        match (self.session.clone(), self.folder()) {
            (Some(session), Some(folder)) if !self.is_busy() => {
                self.begin(Stage::Listing);
                self.asked = Some(folder.clone());
                vec![Cmd::List { session, folder }]
            }
            _ => Vec::new(),
        }
    }

    fn listed(&mut self, result: Result<(Session, Vec<RemoteFile>), String>) {
        self.stage = match result {
            Ok((session, files)) => {
                self.session = Some(session);
                self.found(files)
            }
            Err(why) => self.ended(why),
        };
    }

    fn download(&mut self) -> Vec<Cmd> {
        let Stage::Listed(files) = &self.stage else { return Vec::new() };
        let (Some(session), Some(folder)) = (self.session.clone(), self.folder()) else {
            return Vec::new();
        };
        let files = files.clone();
        self.begin(Stage::Downloading { done: 0, total: files.len(), failed: 0 });
        let account = self.account.clone().unwrap_or_default();
        vec![Cmd::Download { session, files, folder, account }]
    }

    const fn fetched(&mut self, done_now: usize, fetched: &Fetched) {
        if let Stage::Downloading { done, failed, .. } = &mut self.stage {
            *done = done_now;
            if matches!(fetched, Fetched::Failed(..)) {
                *failed += 1;
            }
        }
    }

    /// Imports what was downloaded, unless it was no longer waited for.
    fn downloaded(&mut self, result: Result<(Session, Vec<Fetched>, PathBuf), String>) -> Effect {
        if !matches!(self.stage, Stage::Downloading { .. }) {
            return Effect::None;
        }
        match result {
            Ok((session, outcomes, folder)) => {
                self.session = Some(session);
                self.stage = summary(&outcomes, folder.clone());
                Effect::UseSource(folder)
            }
            Err(why) => {
                self.stage = self.ended(why);
                Effect::None
            }
        }
    }
}

fn summary(outcomes: &[Fetched], folder: PathBuf) -> Stage {
    let count = |want: fn(&Fetched) -> bool| outcomes.iter().filter(|o| want(o)).count();
    let failed = outcomes
        .iter()
        .filter_map(|o| match o {
            Fetched::Failed(path, why) => Some(format!("{}: {why}", path.display())),
            _ => None,
        })
        .collect();
    Stage::Done {
        saved: count(|o| matches!(o, Fetched::Saved(_))),
        already: count(|o| matches!(o, Fetched::AlreadyHere(_))),
        failed,
        folder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tests::session;

    fn remote() -> RemoteFile {
        RemoteFile {
            id: "x".into(),
            relative: "a.jpg".into(),
            size: None,
            md5: None,
            modified: None,
        }
    }

    fn signed_in() -> Drive {
        let mut drive = Drive::default();
        drop(drive.on(Msg::ClientId("id".into())));
        drop(drive.on(Msg::ClientSecret("secret".into())));
        drop(drive.on(Msg::SignedIn(Ok((session(), "Ann".into())))));
        drive
    }

    #[test]
    fn signing_in_needs_a_client_id() {
        let mut drive = Drive::default();
        assert!(drive.on(Msg::SignIn).0.is_empty());
        drop(drive.on(Msg::ClientId("id".into())));
        assert!(matches!(&drive.on(Msg::SignIn).0[..], [Cmd::SignIn(client)] if client.id == "id"));
        assert!(drive.is_busy());
        assert!(matches!(&drive.on(Msg::Cancel).0[..], [Cmd::Cancel]));
        drop(drive.on(Msg::SignedIn(Err("cancelled".into()))));
        assert_eq!(drive.stage, Stage::Idle, "as was asked");
        drop(drive.on(Msg::SignIn));
        drop(drive.on(Msg::SignedIn(Err("denied".into()))));
        assert_eq!(drive.stage, Stage::Failed("denied".into()));
    }

    #[test]
    fn signing_out_stops_the_work_and_what_it_still_brings_is_ignored() {
        let mut drive = listed();
        drop(drive.on(Msg::Download));
        assert!(matches!(&drive.on(Msg::SignOut).0[..], [Cmd::Cancel]));
        let late = Msg::Downloaded(Ok((session(), Vec::new(), "/stage".into())));
        assert_eq!(drive.on(late).1, Effect::None);
        drop(drive.on(Msg::Listed(Ok((session(), vec![remote()])))));
        assert!(drive.session.is_none() && drive.stage == Stage::Idle);
        assert!(drive.on(Msg::SignOut).0.is_empty(), "nothing is under way");
        assert_eq!(drive.folder().as_deref(), Some("1234567890abc"), "ready for the next account");
    }

    fn listed() -> Drive {
        let mut drive = signed_in();
        assert_eq!(drive.account.as_deref(), Some("Ann"));
        drop(drive.on(Msg::Link("https://drive.google.com/drive/folders/1234567890abc".into())));
        assert!(
            matches!(&drive.on(Msg::List).0[..], [Cmd::List { folder, .. }] if folder == "1234567890abc")
        );
        assert!(drive.on(Msg::List).0.is_empty());
        drop(drive.on(Msg::Listed(Ok((session(), vec![remote(), remote()])))));
        drive
    }

    #[test]
    fn listing_then_downloading_ends_with_a_source_folder() {
        let mut drive = listed();
        assert!(
            matches!(&drive.on(Msg::Download).0[..], [Cmd::Download { files, .. }] if files.len() == 2)
        );
        drop(drive.on(Msg::Fetched(1, Box::new(Fetched::Failed("a.jpg".into(), "x".into())))));
        assert_eq!(drive.stage, Stage::Downloading { done: 1, total: 2, failed: 1 });
        let outcomes = vec![
            Fetched::Saved("a".into()),
            Fetched::AlreadyHere("b".into()),
            Fetched::Failed("c".into(), "x".into()),
        ];
        let (_, effect) = drive.on(Msg::Downloaded(Ok((session(), outcomes, "/stage".into()))));
        assert_eq!(effect, Effect::UseSource("/stage".into()));
        assert!(
            matches!(&drive.stage, Stage::Done { saved: 1, already: 1, failed, .. } if failed.len() == 1)
        );
    }

    #[test]
    fn photos_found_in_one_folder_are_not_downloaded_after_changing_to_another() {
        let mut drive = listed();
        drop(drive.on(Msg::Link("https://drive.google.com/open?id=1234567890abc".into())));
        assert!(matches!(&drive.stage, Stage::Listed(_)), "the same folder by another link");
        drop(drive.on(Msg::Link("https://drive.google.com/drive/folders/another67890".into())));
        assert_eq!(drive.stage, Stage::Idle);
        assert!(drive.on(Msg::Download).0.is_empty());
        assert_eq!(drive.on(Msg::List).0.len(), 1);
        drop(drive.on(Msg::Link(String::new())));
        drop(drive.on(Msg::Listed(Ok((session(), vec![remote()])))));
        assert_eq!(drive.stage, Stage::Idle, "the answer is for the folder left");
    }

    #[test]
    fn failures_and_signing_out_reset_the_panel() {
        let mut drive = signed_in();
        assert!(drive.on(Msg::Download).0.is_empty());
        drop(drive.on(Msg::Link("https://drive.google.com/drive/folders/1234567890abc".into())));
        drop(drive.on(Msg::List));
        drop(drive.on(Msg::Listed(Err("quota".into()))));
        assert_eq!(drive.stage, Stage::Failed("quota".into()));
        let mut drive = listed();
        drop(drive.on(Msg::Download));
        assert_eq!(drive.on(Msg::Downloaded(Err("net".into()))).1, Effect::None);
        assert_eq!(drive.stage, Stage::Failed("net".into()));
        drop(drive.on(Msg::SignOut));
        assert!(drive.session.is_none() && drive.client.is_set());
        assert!(drive.on(Msg::Cancel).0.is_empty());
    }
}
