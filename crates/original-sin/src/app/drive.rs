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
    Downloading { done: usize, total: usize, failed: usize },
    Done { saved: usize, already: usize, failed: Vec<String> },
    Failed(String),
}

#[derive(Debug)]
pub struct Drive {
    pub client: Client,
    pub session: Option<Session>,
    pub account: Option<String>,
    pub link: String,
    pub stage: Stage,
}

impl Default for Drive {
    fn default() -> Self {
        Self {
            client: Client::default(),
            session: None,
            account: None,
            link: String::new(),
            stage: Stage::Idle,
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
    Download { session: Session, files: Vec<RemoteFile>, folder: String },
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
            Msg::Cancel if self.is_busy() => vec![Cmd::Cancel],
            other => {
                self.settle(other);
                Vec::new()
            }
        }
    }

    /// What is typed, signing in and out, and the files listed.
    fn settle(&mut self, msg: Msg) {
        match msg {
            Msg::ClientId(id) => self.client.id = id,
            Msg::ClientSecret(secret) => self.client.secret = secret,
            Msg::Link(link) => self.link = link,
            Msg::SignedIn(result) => self.signed_in(result),
            Msg::SignOut => {
                *self =
                    Self { client: self.client.clone(), link: self.link.clone(), ..Self::default() }
            }
            Msg::Listed(result) => self.listed(result),
            _ => {}
        }
    }

    fn sign_in(&mut self) -> Vec<Cmd> {
        self.stage = Stage::SigningIn;
        vec![Cmd::SignIn(self.client.clone())]
    }

    fn signed_in(&mut self, result: Result<(Session, String), String>) {
        match result {
            Ok((session, account)) => {
                self.session = Some(session);
                self.account = Some(account);
                self.stage = Stage::Idle;
            }
            Err(why) => self.stage = Stage::Failed(why),
        }
    }

    fn list(&mut self) -> Vec<Cmd> {
        let (Some(session), Some(folder)) = (self.session.clone(), self.folder()) else {
            return Vec::new();
        };
        if self.is_busy() {
            return Vec::new();
        }
        self.stage = Stage::Listing;
        vec![Cmd::List { session, folder }]
    }

    fn listed(&mut self, result: Result<(Session, Vec<RemoteFile>), String>) {
        self.stage = match result {
            Ok((session, files)) => {
                self.session = Some(session);
                Stage::Listed(files)
            }
            Err(why) => Stage::Failed(why),
        };
    }

    fn download(&mut self) -> Vec<Cmd> {
        let Stage::Listed(files) = &self.stage else { return Vec::new() };
        let (Some(session), Some(folder)) = (self.session.clone(), self.folder()) else {
            return Vec::new();
        };
        let files = files.clone();
        self.stage = Stage::Downloading { done: 0, total: files.len(), failed: 0 };
        vec![Cmd::Download { session, files, folder }]
    }

    const fn fetched(&mut self, done_now: usize, fetched: &Fetched) {
        if let Stage::Downloading { done, failed, .. } = &mut self.stage {
            *done = done_now;
            if matches!(fetched, Fetched::Failed(..)) {
                *failed += 1;
            }
        }
    }

    fn downloaded(&mut self, result: Result<(Session, Vec<Fetched>, PathBuf), String>) -> Effect {
        match result {
            Ok((session, outcomes, folder)) => {
                self.session = Some(session);
                self.stage = summary(&outcomes);
                Effect::UseSource(folder)
            }
            Err(why) => {
                self.stage = Stage::Failed(why);
                Effect::None
            }
        }
    }
}

fn summary(outcomes: &[Fetched]) -> Stage {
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
    }
}

#[cfg(test)]
mod tests {
    use sin_cloud::oauth::Tokens;

    use super::*;

    fn session() -> Session {
        Session::new(
            Client::default(),
            Tokens { access_token: "a".into(), refresh_token: None, expires_in: None },
        )
    }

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
        drop(drive.on(Msg::SignedIn(Err("denied".into()))));
        assert_eq!(drive.stage, Stage::Failed("denied".into()));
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
            matches!(&drive.stage, Stage::Done { saved: 1, already: 1, failed } if failed.len() == 1)
        );
    }

    #[test]
    fn failures_and_signing_out_reset_the_panel() {
        let mut drive = signed_in();
        assert!(drive.on(Msg::Download).0.is_empty());
        drop(drive.on(Msg::Listed(Err("quota".into()))));
        assert_eq!(drive.stage, Stage::Failed("quota".into()));
        let (_, effect) = drive.on(Msg::Downloaded(Err("net".into())));
        assert_eq!(effect, Effect::None);
        drop(drive.on(Msg::SignOut));
        assert!(drive.session.is_none() && drive.client.is_set());
        assert!(drive.on(Msg::Cancel).0.is_empty());
    }
}
