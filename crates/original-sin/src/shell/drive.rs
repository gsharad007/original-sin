//! Effects of the Google Drive panel: sign-in through the browser, listing a
//! folder and downloading it into a staging folder for import.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use sin_cloud::drive::{Drive, Fetched, RemoteFile};
use sin_cloud::http::Transport;
use sin_cloud::oauth::{Client, DRIVE, Pending, Session};

use super::system::open_path;
use super::{Post, cache_folder, detach};
use crate::app::drive::{Cmd, Msg};

const SIGN_IN_WAIT: Duration = Duration::from_mins(5);

pub(super) fn run(command: Cmd, post: Post, stop: &Arc<AtomicBool>, web: Arc<dyn Transport>) {
    let stop = Arc::clone(stop);
    match command {
        Cmd::SignIn(client) => {
            detach(move || post.send(Msg::SignedIn(sign_in(web.as_ref(), &client))));
        }
        Cmd::List { session, folder } => {
            detach(move || post.send(Msg::Listed(list(web.as_ref(), session, &folder, &stop))));
        }
        Cmd::Download { session, files, folder, account } => {
            let into = staging(&folder, &account);
            detach(move || {
                let job = Download { session, files: &files, into, stop: &stop };
                post.send(Msg::Downloaded(download(web.as_ref(), job, &post)));
            });
        }
        Cmd::Cancel => stop.store(true, std::sync::atomic::Ordering::Relaxed),
    }
}

pub(super) fn sign_in(web: &dyn Transport, client: &Client) -> Result<(Session, String), String> {
    let (pending, url) = Pending::begin(client, DRIVE).map_err(|e| e.to_string())?;
    open_path(std::path::Path::new(&url));
    let tokens = pending.finish(web, client, SIGN_IN_WAIT).map_err(|e| e.to_string())?;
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
