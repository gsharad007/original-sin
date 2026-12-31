//! Effects of the Google Drive panel: sign-in through the browser, listing a
//! folder and downloading it into a staging folder for import.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use sin_cloud::drive::{Drive, Fetched, RemoteFile};
use sin_cloud::http::Transport;
use sin_cloud::oauth::{Client, DRIVE, Pending, Session};
use sin_engine::Cancel;

use super::system::try_open;
use super::{Post, cache_folder, detach};
use crate::app::drive::{Cmd, Msg};

const SIGN_IN_WAIT: Duration = Duration::from_mins(5);

/// Does the command with a flag of its own in `stop`, so that work asked to
/// stop does not go on when more is started.
pub(super) fn run(command: Cmd, post: Post, stop: &mut Cancel, web: Arc<dyn Transport>) {
    if matches!(command, Cmd::Cancel) {
        return stop.request();
    }
    *stop = Cancel::default();
    let stop = stop.clone();
    detach(move || work(command, web.as_ref(), (&stop, &post)));
}

/// Does the work, and tells what it brought once it is done or was stopped.
fn work(command: Cmd, web: &dyn Transport, (stop, post): (&Cancel, &Post)) {
    post.send(match command {
        Cmd::SignIn(client) => Msg::SignedIn(sign_in(web, &client, stop)),
        Cmd::List { session, folder } => Msg::Listed(list(web, session, &folder, stop.flag())),
        Cmd::Download { session, files, folder, account } => {
            let into = staging(&folder, &account);
            let job = Download { session, files: &files, into, stop: stop.flag() };
            Msg::Downloaded(download(web, job, post))
        }
        Cmd::Cancel => return,
    });
}

pub(super) fn sign_in(
    web: &dyn Transport,
    client: &Client,
    stop: &Cancel,
) -> Result<(Session, String), String> {
    let (pending, url) = Pending::begin(client, DRIVE).map_err(|e| e.to_string())?;
    try_open(std::path::Path::new(&url))
        .map_err(|why| format!("the browser did not open: {why}"))?;
    let waiting = (SIGN_IN_WAIT, stop.flag());
    let tokens = pending.finish(web, client, waiting).map_err(|e| e.to_string())?;
    let mut drive = Drive::new(web, Session::new(client.clone(), tokens));
    let account = drive.who().map_err(|e| e.to_string())?;
    Ok((drive.into_session(), account))
}

fn list(
    web: &dyn Transport,
    session: Session,
    folder: &str,
    stop: &AtomicBool,
) -> Result<(Session, Vec<RemoteFile>), String> {
    let mut drive = Drive::new(web, session);
    let files = drive.list_media(folder, stop).map_err(|e| e.to_string())?;
    Ok((drive.into_session(), files))
}

/// Where a Drive folder is downloaded before it is imported. Every account
/// calls the whole of its Drive `root`, so that is kept by account.
fn staging(folder: &str, account: &str) -> PathBuf {
    let named = if folder == "root" { format!("root of {account}") } else { folder.to_owned() };
    let safe = sin_cloud::drive::safe_name(&named);
    cache_folder().unwrap_or_else(std::env::temp_dir).join("drive").join(safe)
}

struct Download<'a> {
    session: Session,
    files: &'a [RemoteFile],
    into: PathBuf,
    stop: &'a AtomicBool,
}

type Downloaded = Result<(Session, Vec<Fetched>, PathBuf), String>;

fn download(web: &dyn Transport, job: Download<'_>, post: &Post) -> Downloaded {
    std::fs::create_dir_all(&job.into).map_err(|e| e.to_string())?;
    let mut drive = Drive::new(web, job.session);
    let report =
        |done: usize, fetched: &Fetched| post.send(Msg::Fetched(done, Box::new(fetched.clone())));
    let outcomes = drive.download(job.files, &job.into, job.stop, &report);
    Ok((drive.into_session(), outcomes, job.into))
}

#[cfg(test)]
mod tests;
