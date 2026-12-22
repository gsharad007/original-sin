//! Bringing shared albums up to date with their Drive folders on a worker
//! thread: making and sharing each folder, putting in Drive's bin the
//! copies of photos changed or taken out, sending new and changed copies,
//! and saving what the family added in the library.

use std::collections::BTreeSet;
use std::path::Path;

use sin_catalog::shares::{Member, Share};
use sin_cloud::drive::{Drive, Fetched, RemoteFile, safe_name};
use sin_cloud::http::Transport;
use sin_engine::Cancel;
use sin_output::export::ExportOptions;

use super::super::Post;
use super::sharing::{send, signed_in};
use crate::app::library::family::{Msg, Outgoing, Photo, Update, Updating, merge_updates};
use crate::app::tasks::{self, Kind};

/// The folder in the library that photos from shared albums are saved in,
/// one folder for each album.
const FOLDER: &str = "Shared albums";

/// Brings each album up to date in turn, counting photos sent.
pub(super) fn update(job: Updating, web: &dyn Transport, cancel: &Cancel, post: &Post) {
    let Updating { root, albums, options, signing } = job;
    let total = albums.iter().map(|album| album.photos.len()).sum();
    let updated = signed_in(web, signing, post).map(|session| {
        let mut drive = Drive::new(web, session);
        let mut work = Work { root: &root, options: &options, cancel, post, done: 0, total };
        albums.into_iter().map(|album| work.album(&mut drive, album)).collect()
    });
    post.send(Msg::Updated(root, updated));
}

/// What every album's update shares: where, how, and how far along.
struct Work<'a> {
    root: &'a Path,
    options: &'a ExportOptions,
    cancel: &'a Cancel,
    post: &'a Post,
    done: usize,
    total: usize,
}

impl Work<'_> {
    /// One album brought up to date as far as it could be; what could not
    /// be done is told, and the record says what was.
    fn album(&mut self, drive: &mut Drive<'_>, outgoing: Outgoing) -> Update {
        let Outgoing { name, mut share, photos, away } = outgoing;
        let mut update = Update { name, ..Update::default() };
        if let Err(why) = self.bring(drive, &mut share, (&photos, &away), &mut update) {
            update.failed.push(why);
        }
        update.stopped = self.cancel.is_requested();
        update.share = share;
        update
    }

    fn bring(
        &mut self,
        drive: &mut Drive<'_>,
        share: &mut Share,
        (photos, away): (&[Photo], &BTreeSet<String>),
        update: &mut Update,
    ) -> Result<(), String> {
        if share.folder.is_empty() {
            share.folder = drive.make_folder(&update.name).map_err(|e| e.to_string())?;
        }
        tell(drive, share, update);
        let files = drive.list_media(&share.folder, self.cancel.flag());
        let files = files.map_err(|e| e.to_string())?;
        let there: BTreeSet<String> = files.iter().map(|file| file.id.clone()).collect();
        let mut members: Vec<Member> = photos.iter().map(member).collect();
        members.extend(kept_as_sent(share, away));
        let plan = share.plan(&members, &there);
        self.bin(drive, share, &plan.remove, update);
        self.send_all(drive, share, (photos, &plan.send), update);
        let wanted: BTreeSet<&String> = plan.fetch.iter().collect();
        let fetch: Vec<RemoteFile> = files.into_iter().filter(|f| wanted.contains(&f.id)).collect();
        self.fetch(drive, share, &fetch, update);
        share.forget_gone(&members, &there);
        Ok(())
    }

    fn bin(&self, drive: &mut Drive<'_>, share: &mut Share, ids: &[String], update: &mut Update) {
        for id in ids.iter().take_while(|_| !self.cancel.is_requested()) {
            match drive.bin(id) {
                Ok(()) => {
                    share.removed(id);
                    update.removed += 1;
                }
                Err(why) => update.failed.push(format!("{}: {why}", update.name)),
            }
        }
    }

    fn send_all(
        &mut self,
        drive: &mut Drive<'_>,
        share: &mut Share,
        (photos, keys): (&[Photo], &[String]),
        update: &mut Update,
    ) {
        let wanted: BTreeSet<&String> = keys.iter().collect();
        for photo in photos.iter().filter(|photo| wanted.contains(&photo.key)) {
            if self.cancel.is_requested() {
                return;
            }
            let item = (self.root, &photo.item);
            match send(drive, &share.folder, item, self.options, photo.whole) {
                Ok(id) => {
                    share.sent_copy(&photo.key, &id, &photo.look);
                    update.sent += 1;
                }
                Err(why) => update.failed.push(format!("{}: {why}", photo.item.file_name)),
            }
            self.done += 1;
            self.post.send(tasks::Msg::Progress(Kind::Family, self.done, self.total));
        }
    }

    /// Saves what the family added below the album's own folder.
    fn fetch(
        &self,
        drive: &mut Drive<'_>,
        share: &mut Share,
        files: &[RemoteFile],
        update: &mut Update,
    ) {
        let into = self.root.join(FOLDER).join(safe_name(&update.name));
        let fetched = drive.download(files, &into, self.cancel.flag(), &|_, _| {});
        for (file, fetched) in files.iter().zip(fetched) {
            match fetched {
                Fetched::Saved(path) | Fetched::AlreadyHere(path) => {
                    let relative = path.strip_prefix(self.root).unwrap_or(&path).to_path_buf();
                    share.received_file(&file.id, &sin_catalog::Albums::key(&relative));
                    update.received.push(relative);
                }
                Fetched::Failed(path, why) => {
                    update.failed.push(format!("{}: {why}", name_of(&path)));
                }
            }
        }
    }
}

/// Shares the folder with each person not yet told; Google emails them.
fn tell(drive: &mut Drive<'_>, share: &mut Share, update: &mut Update) {
    for address in share.untold() {
        match drive.share_with(&share.folder, &address, share.can_add) {
            Ok(()) => drop(share.told.insert(address)),
            Err(why) => update.failed.push(format!("sharing with {address}: {why}")),
        }
    }
}

fn member(photo: &Photo) -> Member {
    Member { key: photo.key.clone(), look: photo.look.clone() }
}

/// Photos of the album not to be found now, looking as they were sent, so
/// their copies stay as they are.
fn kept_as_sent(share: &Share, away: &BTreeSet<String>) -> Vec<Member> {
    let sent = share.sent.iter().filter(|(key, _)| away.contains(*key));
    sent.map(|(key, sent)| Member { key: key.clone(), look: sent.look.clone() }).collect()
}

/// Keeps what updating did in the library at `root`, which is not open.
pub(super) fn keep(root: &Path, updates: Vec<Update>) -> std::io::Result<()> {
    let (mut shares, mut albums) = (sin_library::load_shares(root), sin_library::load_albums(root));
    let received = merge_updates(updates, &mut shares, &mut albums);
    sin_library::save_shares(root, &shares)?;
    if received { sin_library::save_albums(root, &albums) } else { Ok(()) }
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into())
}
