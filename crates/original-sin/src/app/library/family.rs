//! Albums shared with family through Google Drive folders.
//!
//! Each shared album has a Drive folder of copies, shared with the people
//! named. Updating sends what is new or changed, takes out what left the
//! album, and brings photos the family put in the folder into the library
//! and the album.
//!
//! What has gone each way is kept in the library, so every computer the
//! library is on knows it. The sign-in is the Import tab's, as for uploads.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sin_catalog::shares::Share;
use sin_catalog::{Albums, Shares};
use sin_output::export::{self, ExportItem, ExportOptions};

use super::reread::Change;
use super::upload::Signing;
use super::{Cmd, Library};
use crate::app::tasks::Kind;
use crate::text;

#[derive(Debug)]
pub enum Msg {
    /// Open the dialog for sharing this album.
    Open(String),
    Close,
    People(String),
    CanAdd(bool),
    /// Share the album with the people written, and send it.
    Share,
    /// Stop keeping this album up to date.
    Stop(String),
    /// Bring every shared album up to date.
    Update,
    /// How updating went, for the library it was asked of.
    Updated(PathBuf, Result<Vec<Update>, String>),
}

/// The sharing dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asking {
    pub album: Option<String>,
    /// The addresses, as written.
    pub people: String,
    pub can_add: bool,
}

/// Shared albums to bring up to date, with copies made as the export
/// settings say.
#[derive(Debug, PartialEq, Eq)]
pub struct Updating {
    pub root: PathBuf,
    pub albums: Vec<Outgoing>,
    /// The export settings; their folder is not used.
    pub options: ExportOptions,
    pub signing: Signing,
}

/// One shared album: its record and its photos as they are now.
#[derive(Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub name: String,
    pub share: Share,
    pub photos: Vec<Photo>,
    /// The photos in the album that the library does not show now, such as
    /// those on a disk that is not plugged in, as albums keep them.
    pub away: BTreeSet<String>,
}

/// A photo in a shared album.
#[derive(Debug, PartialEq, Eq)]
pub struct Photo {
    /// Its path in the library, as albums keep it.
    pub key: String,
    pub item: ExportItem,
    /// How a copy of it would be made now.
    pub look: String,
    /// Sent as the file it is, as videos are.
    pub whole: bool,
}

/// How one album's update went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub name: String,
    /// The record, with what was done.
    pub share: Share,
    /// Photos the family added, as saved in the library.
    pub received: Vec<PathBuf>,
    pub sent: usize,
    pub removed: usize,
    /// A line for each thing that could not be done.
    pub failed: Vec<String>,
    pub stopped: bool,
}

impl Library {
    pub(super) fn family(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Open(album) => self.ask_to_share(album),
            Msg::Close => self.sharing.album = None,
            Msg::People(people) => self.sharing.people = people,
            Msg::CanAdd(can_add) => self.sharing.can_add = can_add,
            Msg::Share => return self.share_album(),
            Msg::Stop(album) => return self.stop_sharing(&album),
            Msg::Update => return self.update_shared(None),
            Msg::Updated(root, updated) => return self.updated(root, updated),
        }
        Vec::new()
    }

    /// Opens the dialog with whom the album is already shared.
    fn ask_to_share(&mut self, album: String) {
        let share = self.shares.get(&album);
        let people = share.map(|share| share.people.iter().cloned().collect::<Vec<_>>());
        self.sharing = Asking {
            people: people.unwrap_or_default().join(", "),
            can_add: share.is_some_and(|share| share.can_add),
            album: Some(album),
        };
    }

    fn share_album(&mut self) -> Vec<Cmd> {
        let Some(album) = self.sharing.album.take() else { return Vec::new() };
        let people = addresses(&self.sharing.people);
        if people.is_empty() {
            self.notice = Some("Write the email address of at least one person.".to_owned());
            self.sharing.album = Some(album);
            return Vec::new();
        }
        let mut share = self.shares.get(&album).cloned().unwrap_or_default();
        share.set_people(people, self.sharing.can_add);
        self.shares.set(&album, share);
        let mut commands = self.save_shares();
        commands.extend(self.share_now(&album));
        commands
    }

    /// Makes the change in Google Drive too, or says when that will be.
    fn share_now(&mut self, album: &str) -> Vec<Cmd> {
        let update = self.update_shared(Some(album));
        if update.is_empty() {
            let why = self.notice.take().unwrap_or_default();
            let when = "Google Drive hears of the change when you next update the shared albums.";
            self.notice = Some(format!("{why} {when}"));
        }
        update
    }

    fn stop_sharing(&mut self, album: &str) -> Vec<Cmd> {
        if self.shares.stop(album).is_none() {
            return Vec::new();
        }
        self.notice = Some(no_longer_kept(album));
        self.save_shares()
    }

    /// Stops sharing each album made or deleted since `before`, giving how
    /// each was shared: a new album of an old one's name is not for the
    /// people the old one was for.
    pub(super) fn unshare_since(&mut self, before: &Albums) -> Vec<Shared> {
        let there = |albums: &Albums, name: &str| albums.names().any(|album| album == name);
        let changed = |name: &&str| there(before, name) != there(&self.catalog.albums, name);
        let names: Vec<String> = self.shares.names().filter(changed).map(str::to_owned).collect();
        let mut were = Vec::new();
        for name in names {
            were.push(self.share_as((name, None)));
        }
        were
    }

    /// Shares an album this way, or not at all, giving how it was.
    pub(super) fn share_as(&mut self, (name, share): Shared) -> Shared {
        let was = self.shares.stop(&name);
        if let Some(share) = share {
            self.shares.set(&name, share);
        }
        (name, was)
    }

    pub(super) fn save_shares(&mut self) -> Vec<Cmd> {
        self.changing([Change::Shares]);
        let root = self.root.clone();
        root.map(|root| Cmd::SaveShares { root, shares: self.shares.clone() }).into_iter().collect()
    }

    /// Brings one shared album, or all of them, up to date. Albums since
    /// deleted are left as they are.
    fn update_shared(&mut self, only: Option<&str>) -> Vec<Cmd> {
        let Some(root) = self.root.clone() else { return Vec::new() };
        let names = self.shares.names().filter(|name| only.is_none_or(|only| only == *name));
        let albums: Vec<Outgoing> =
            names.filter_map(|name| self.outgoing(name.to_owned())).collect();
        if albums.is_empty() {
            self.notice = Some("No albums are shared yet.".to_owned());
            return Vec::new();
        }
        let options = self.export_options(PathBuf::new());
        let total = albums.iter().map(|album| album.photos.len()).sum();
        let job = Updating { root, albums, options, signing: Signing::default() };
        self.start(Kind::Family, total, Cmd::Family(Box::new(job)))
    }

    /// The album's record and photos, if the album is still there.
    fn outgoing(&self, name: String) -> Option<Outgoing> {
        let share = self.shares.get(&name)?.clone();
        self.catalog.albums.names().any(|album| album == name).then_some(())?;
        let options = self.export_options(PathBuf::new());
        let entries = self.catalog.entries().iter();
        let members: Vec<usize> = (0..self.catalog.entries().len())
            .zip(entries)
            .filter(|(_, entry)| {
                !entry.is_copy() && self.catalog.albums.contains(&name, entry.path())
            })
            .map(|(at, _)| at)
            .collect();
        let photos = self.share_photos(&members, &options);
        let all = self.catalog.albums.members(&name).into_iter();
        let away = all.filter(|path| self.catalog.find(path).is_none());
        let away = away.map(|path| Albums::key(&path)).collect();
        Some(Outgoing { name, share, photos, away })
    }

    /// Each photo as a copy would be made of it, named as the photo is.
    fn share_photos(&self, members: &[usize], options: &ExportOptions) -> Vec<Photo> {
        let items = members.iter().filter_map(|&at| self.catalog.get(at));
        items
            .map(|entry| {
                let path = entry.path();
                let whole = entry.is_video();
                let file_name = if whole {
                    name_of(path)
                } else {
                    format!("{}.{}", stem_of(path), options.format.extension(path))
                };
                let item = self.export_item(entry, file_name);
                let look = export::look_of(&item, entry.facts.content, options);
                Photo { key: Albums::key(path), item, look, whole }
            })
            .collect()
    }

    /// Takes in what updating did: the records, and the family's photos
    /// into their albums, where the library's watch then shows them.
    fn updated(&mut self, root: PathBuf, answer: Result<Vec<Update>, String>) -> Vec<Cmd> {
        let current = self.root.as_ref() == Some(&root);
        if current {
            self.tasks.finish(Kind::Family);
        }
        match answer {
            Ok(updates) if current && self.is_open() => {
                self.notice = Some(told(&updates));
                self.take_in_updates(root, updates)
            }
            Ok(updates) => {
                // WHY: a library still opening may have read its record before this joins it
                self.noticed |= current;
                vec![Cmd::KeepUpdates { root, updates }]
            }
            Err(why) if current => {
                self.notice = Some(format!("Could not update the shared albums: {why}"));
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }

    fn take_in_updates(&mut self, root: PathBuf, updates: Vec<Update>) -> Vec<Cmd> {
        let received = merge_updates(updates, &mut self.shares, &mut self.catalog.albums);
        let mut commands = self.save_shares();
        if received {
            self.changing([Change::Albums]);
            self.recount();
            commands.push(Cmd::SaveAlbums { root, albums: self.catalog.albums.clone() });
        }
        commands
    }
}

/// An album's name and how it is shared, if it is.
pub(super) type Shared = (String, Option<Share>);

pub(super) fn no_longer_kept(album: &str) -> String {
    format!(
        "\u{201c}{album}\u{201d} is no longer kept up to date. Its Drive folder stays shared as it \
            is; remove it in Google Drive to stop sharing it."
    )
}

/// Keeps each album's record, merged with what the record came to say
/// meanwhile (copies another computer sent that a reopening read), and
/// puts what the family added in the album; says whether they added any.
/// Who it is for stays as the record says now.
pub(crate) fn merge_updates(
    updates: Vec<Update>,
    shares: &mut Shares,
    albums: &mut Albums,
) -> bool {
    let mut received = false;
    for Update { name, mut share, received: photos, .. } in updates {
        let Some(now) = shares.get(&name) else { continue };
        share.catch_up(now.clone());
        shares.set(&name, share);
        received |= albums.add(&name, photos.iter().map(PathBuf::as_path));
    }
    received
}

/// The addresses in a text, split at commas, semicolons and spaces.
pub(crate) fn addresses(text: &str) -> BTreeSet<String> {
    let words = text.split([',', ';', ' ', '\n', '\t']).map(str::trim);
    words.filter(|word| word.contains('@')).map(str::to_lowercase).collect()
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn stem_of(path: &std::path::Path) -> String {
    path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What to tell the user once updating ends.
#[must_use]
pub(crate) fn told(updates: &[Update]) -> String {
    let sum = |count: fn(&Update) -> usize| updates.iter().map(count).sum::<usize>();
    let (sent, removed) = (sum(|u| u.sent), sum(|u| u.removed));
    let received = sum(|u| u.received.len());
    let failed: Vec<&String> = updates.iter().flat_map(|u| &u.failed).collect();
    let albums = if let [only] = updates {
        format!("\u{201c}{}\u{201d}", only.name)
    } else {
        format!("{} shared albums", text::count(updates.len()))
    };
    let stopped = updates.iter().any(|u| u.stopped);
    let begun = if stopped { "Stopped updating" } else { "Updated" };
    let said = format!("{begun} {albums}.{}", done(sent, removed, received));
    match failed.as_slice() {
        [] => said,
        [only] => format!("{said} Not done: {only}"),
        [first, ..] => format!("{said} {} things not done, the first: {first}", failed.len()),
    }
}

/// " n photos sent, n taken out, n added by family.", leaving out
/// noughts; nothing if all are.
fn done(sent: usize, removed: usize, received: usize) -> String {
    let counts = [(sent, "sent"), (removed, "taken out"), (received, "added by family")];
    let done: Vec<String> = counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{} {what}", text::photos(*count)))
        .collect();
    if done.is_empty() { String::new() } else { format!(" {}.", done.join(", ")) }
}

#[cfg(test)]
mod tests;
