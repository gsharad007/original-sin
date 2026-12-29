//! Sharing on a worker thread: making a web gallery, and uploading copies
//! to a new Google Drive folder, signing in first if need be.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sin_cloud::drive::Drive;
use sin_cloud::drive::upload::{Upload, folder_link};
use sin_cloud::http::{Content, Transport};
use sin_cloud::oauth::Session;
use sin_engine::Cancel;
use sin_output::export::{self, ExportItem, ExportOptions, Format};

use super::super::Post;
use crate::app::drive;
use crate::app::library::share::{Making, Msg};
use crate::app::library::upload::{self, Signing, Uploaded, Uploading};
use crate::app::tasks::{self, Kind};

/// How long to wait after the first failed try of a file; each later
/// wait is twice as long.
const PAUSE: Duration = Duration::from_secs(2);

/// Makes a web gallery, counting the photos as they are made.
pub(super) fn gallery(making: &Making, cancel: &Cancel, post: &Post) {
    let total = making.items.len();
    let report = post.done_of(Kind::Gallery, total);
    let options = &making.options;
    let made = sin_output::gallery::make(&making.root, &making.items, options, cancel, &report);
    post.send(Msg::Made(made));
}

/// Uploads each copy into a new Drive folder named after the title,
/// counting them as they go.
pub(super) fn upload(job: Uploading, web: &dyn Transport, cancel: &Cancel, post: &Post) {
    let Uploading { root, items, options, title, signing } = job;
    let uploaded = signed_in(web, signing, (cancel, post)).and_then(|session| {
        let mut drive = Drive::new(web, session);
        let folder = drive.make_folder(&title).map_err(|e| e.to_string())?;
        let mut done = Uploaded { link: folder_link(&folder), title, ..Uploaded::default() };
        for (at, item) in items.iter().enumerate() {
            if cancel.is_requested() {
                done.stopped = true;
                break;
            }
            match send(&mut drive, &folder, (&root, item), &options, false) {
                Ok(_) => done.sent += 1,
                Err(why) => done.failed.push(format!("{}: {why}", item.file_name)),
            }
            post.send(tasks::Msg::Progress(Kind::Upload, at + 1, items.len()));
        }
        Ok(done)
    });
    post.send(upload::Msg::Uploaded(uploaded));
}

/// The session kept for Drive, or a new one from signing in through the
/// browser, which the Import tab then shows too.
pub(super) fn signed_in(
    web: &dyn Transport,
    signing: Signing,
    (cancel, post): (&Cancel, &Post),
) -> Result<Session, String> {
    if let Some(session) = signing.session {
        return Ok(session);
    }
    let (session, account) = super::super::drive::sign_in(web, &signing.client, cancel)?;
    post.send(drive::Msg::SignedIn(Ok((session.clone(), account))));
    Ok(session)
}

/// Makes one copy as the export settings say, or takes the original file
/// as it is when they say so or it is `whole`, and sends it; gives the new
/// file's id.
pub(super) fn send(
    drive: &mut Drive<'_>,
    folder: &str,
    (root, item): (&Path, &ExportItem),
    options: &ExportOptions,
    whole: bool,
) -> Result<String, String> {
    let content = if whole || options.format == Format::Original {
        Content::File(root.join(&item.relative))
    } else {
        Content::Bytes(Arc::from(export::copy_of(root, item, options)?))
    };
    let file = Upload { name: item.file_name.clone(), content };
    drive.upload(folder, &file, &pause).map_err(|e| e.to_string())
}

fn pause(tries: u32) {
    std::thread::sleep(PAUSE * 2u32.pow(tries.saturating_sub(1)));
}
