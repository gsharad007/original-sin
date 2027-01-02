//! Google Drive: copying photos out of it, and uploading copies into it.
//!
//! Downloads keep a folder's sub-folders, check every byte against Drive's
//! own MD5, and never touch a file that is already on disk. Uploads go
//! into a new folder and are checked the same way.

pub mod share;
pub mod upload;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use md5::{Digest, Md5};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::http::{Failure, Request, Transport, encode};
use crate::oauth::Session;
use sin_cast::SaturatingFrom;
use sin_core::MediaKind;

const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const ABOUT: &str =
    "https://www.googleapis.com/drive/v3/about?fields=user(displayName,emailAddress)";
const FOLDER: &str = "application/vnd.google-apps.folder";
const FIELDS: &str = "nextPageToken,files(id,name,mimeType,size,md5Checksum,modifiedTime)";

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    name: String,
    mime_type: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    md5_checksum: Option<String>,
    #[serde(default)]
    modified_time: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    next_page_token: Option<String>,
    #[serde(default)]
    files: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    user: User,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    email_address: String,
}

/// A photo or video in Drive, and where it will land below the target folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    /// Drive's ID for the file.
    pub id: String,
    /// Where it lands, below the target folder.
    pub relative: PathBuf,
    /// Its size in bytes, if Drive says.
    pub size: Option<u64>,
    /// The MD5 checksum of its bytes in hex, if Drive says.
    pub md5: Option<String>,
    /// When it was last changed, if Drive says.
    pub modified: Option<SystemTime>,
}

/// What became of one download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The file was downloaded to this path.
    Saved(PathBuf),
    /// A file of the same size, and checksum when Drive gives one, was
    /// already at this path, so it was skipped.
    AlreadyHere(PathBuf),
    /// The file for this path could not be downloaded, for the reason given.
    Failed(PathBuf, String),
}

/// The folder ID in a Drive link, or the text itself if it already is one.
/// An empty text, `root` or `My Drive` means the whole of My Drive.
#[must_use]
pub fn folder_id(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("root") || text.eq_ignore_ascii_case("my drive")
    {
        return Some("root".to_owned());
    }
    let after = text
        .split_once("/folders/")
        .map(|(_, rest)| rest)
        .or_else(|| text.split_once("id=").map(|(_, rest)| rest))
        .unwrap_or(text);
    let id: String =
        after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.len() >= 10 || (id == after && !id.is_empty() && !text.contains('/'))).then_some(id)
}

/// Whether a Drive file is a photo or video, by its MIME type or else its
/// extension; Google's own documents never are.
#[must_use]
pub fn is_media(mime_type: &str, name: &str) -> bool {
    let kind =
        name.rsplit_once('.').and_then(|(_, extension)| MediaKind::from_extension(extension));
    mime_type.starts_with("image/")
        || mime_type.starts_with("video/")
        || (!mime_type.starts_with("application/vnd.google-apps.") && kind.is_some())
}

/// A Drive name made safe as one path component on every system.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim_end();
    match trimmed {
        "" | "." | ".." => "_".to_owned(),
        other => other.to_owned(),
    }
}

fn parse_time(text: Option<&str>) -> Option<SystemTime> {
    OffsetDateTime::parse(text?, &Rfc3339).ok().map(SystemTime::from)
}

impl Item {
    fn into_remote(self, folder: &Path) -> RemoteFile {
        RemoteFile {
            relative: folder.join(safe_name(&self.name)),
            size: self.size.and_then(|s| s.parse().ok()),
            md5: self.md5_checksum.map(|m| m.to_ascii_lowercase()),
            modified: parse_time(self.modified_time.as_deref()),
            id: self.id,
        }
    }
}

/// Signed-in access to one Drive.
pub struct Drive<'t> {
    transport: &'t dyn Transport,
    session: Session,
}

impl<'t> Drive<'t> {
    /// Access to the Drive of `session`, through `transport`.
    pub fn new(transport: &'t dyn Transport, session: Session) -> Self {
        Self { transport, session }
    }

    /// The session, with any token refreshed since, to keep for next time.
    #[must_use]
    pub fn into_session(self) -> Session {
        self.session
    }

    fn authorised(&mut self, url: &str) -> Result<Request, Failure> {
        Ok(Request::get(url).with_bearer(&self.session.access(self.transport)?))
    }

    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, Failure> {
        self.send(&Request::get(url))
    }

    /// Sends a request signed in, signing in afresh once if Google says
    /// the access has run out.
    fn send(&mut self, request: &Request) -> Result<Vec<u8>, Failure> {
        let signed = |drive: &mut Self| -> Result<Request, Failure> {
            Ok(request.clone().with_bearer(&drive.session.access(drive.transport)?))
        };
        match self.transport.fetch(&signed(self)?) {
            Err(Failure::Status(401, _)) => {
                self.session.renew(self.transport)?;
                self.transport.fetch(&signed(self)?)
            }
            other => other,
        }
    }

    fn json<T: for<'de> Deserialize<'de>>(&mut self, url: &str) -> Result<T, Failure> {
        serde_json::from_slice(&self.fetch(url)?).map_err(|e| Failure::Format(e.to_string()))
    }

    /// "Name (address)" of the signed-in account.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn who(&mut self) -> Result<String, Failure> {
        let about: About = self.json(ABOUT)?;
        Ok(format!("{} ({})", about.user.display_name, about.user.email_address))
    }

    fn children(&mut self, folder: &str) -> Result<Vec<Item>, Failure> {
        let query = format!("'{}' in parents and trashed=false", folder.replace('\'', "\\'"));
        let base = format!(
            "{FILES}?q={}&fields={}&pageSize=1000&supportsAllDrives=true&includeItemsFromAllDrives=true",
            encode(&query),
            encode(FIELDS)
        );
        let mut items = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let url = token
                .as_ref()
                .map_or_else(|| base.clone(), |t| format!("{base}&pageToken={}", encode(t)));
            let page: Page = self.json(&url)?;
            items.extend(page.files);
            token = page.next_page_token;
            if token.is_none() {
                return Ok(items);
            }
        }
    }

    /// Every photo and video below `folder`, walking its sub-folders.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached, or the walk is stopped.
    pub fn list_media(
        &mut self,
        folder: &str,
        stop: &AtomicBool,
    ) -> Result<Vec<RemoteFile>, Failure> {
        let mut found = Vec::new();
        let mut seen = BTreeSet::from([folder.to_owned()]);
        let mut pending = vec![(folder.to_owned(), PathBuf::new())];
        while let Some((id, at)) = pending.pop() {
            if stop.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let (folders, files): (Vec<Item>, Vec<Item>) =
                self.children(&id)?.into_iter().partition(|item| item.mime_type == FOLDER);
            let new = folders.into_iter().filter(|folder| seen.insert(folder.id.clone()));
            pending.extend(new.map(|folder| (folder.id, at.join(safe_name(&folder.name)))));
            let media = files.into_iter().filter(|file| is_media(&file.mime_type, &file.name));
            found.extend(media.map(|file| file.into_remote(&at)));
        }
        found.sort_by(|a, b| a.relative.cmp(&b.relative));
        Ok(found)
    }

    /// Downloads `files` below `into`; `report` hears after each one. The
    /// file on its way when stopped is given up.
    pub fn download(
        &mut self,
        files: &[RemoteFile],
        into: &Path,
        stop: &AtomicBool,
        report: &dyn Fn(usize, &Fetched),
    ) -> Vec<Fetched> {
        let mut outcomes = Vec::with_capacity(files.len());
        for (done, file) in files.iter().enumerate() {
            let Some(outcome) = self.unless_stopped(file, (into, stop)) else { break };
            report(done + 1, &outcome);
            outcomes.push(outcome);
        }
        outcomes
    }

    /// What came of downloading one file; nothing if stopped before it or
    /// during it.
    fn unless_stopped(
        &mut self,
        file: &RemoteFile,
        (into, stop): (&Path, &AtomicBool),
    ) -> Option<Fetched> {
        let going = || !stop.load(Ordering::Relaxed);
        let outcome = going().then(|| self.download_one(file, (into, stop)))?;
        (going() || !matches!(outcome, Fetched::Failed(..))).then_some(outcome)
    }

    fn download_one(&mut self, file: &RemoteFile, (into, stop): (&Path, &AtomicBool)) -> Fetched {
        let target = into.join(&file.relative);
        let fetched = match file.md5.as_ref().map_or(Ok(None), |md5| held(&target, md5)) {
            Ok(None) => self.save(file, (&target, stop)),
            Ok(Some(here)) => Ok(Fetched::AlreadyHere(here)),
            Err(error) => Err(error.into()),
        };
        fetched.unwrap_or_else(|failure| Fetched::Failed(target, failure.to_string()))
    }

    /// Fetches the file, unless it turns out to be one that is there: Drive
    /// does not say of every file what it holds.
    fn save(
        &mut self,
        file: &RemoteFile,
        (target, stop): (&Path, &AtomicBool),
    ) -> Result<Fetched, Failure> {
        let folder = target.parent().unwrap_or(target);
        fs::create_dir_all(folder)?;
        let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let partial = folder.join(format!(".{name}.partial"));
        let url = format!("{FILES}/{}?alt=media&supportsAllDrives=true", encode(&file.id));
        let mut sink = Hashing { file: File::create(&partial)?, md5: Md5::new(), bytes: 0, stop };
        let written = self.stream_into(&url, &mut sink).and_then(|()| sink.finish(file));
        let placed = written.and_then(|md5| {
            let place = || place(&partial, target).map(Fetched::Saved);
            held(target, &md5)?.map_or_else(place, |here| Ok(Fetched::AlreadyHere(here)))
        });
        if !matches!(placed, Ok(Fetched::Saved(_))) {
            drop(fs::remove_file(&partial));
        }
        placed
    }

    fn stream_into(&mut self, url: &str, sink: &mut Hashing<'_>) -> Result<(), Failure> {
        let request = self.authorised(url)?;
        match self.transport.stream(&request, sink) {
            Err(Failure::Status(401, _)) => {
                self.session.renew(self.transport)?;
                self.transport.stream(&self.authorised(url)?, sink)?;
            }
            other => {
                other?;
            }
        }
        Ok(())
    }
}

/// The file of this content under the name, or one of those a file gets
/// where the name is taken.
fn held(target: &Path, md5: &str) -> io::Result<Option<PathBuf>> {
    for path in names(target).take_while(|path| path.exists()) {
        if path.is_file() && md5_of(&path)? == md5 {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// The name, and those to try after it: `a.jpg`, `a (2).jpg` and so on.
fn names(target: &Path) -> impl Iterator<Item = PathBuf> {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    let (stem, ending) = (stem.to_owned(), format!("{dot}{extension}"));
    let folder = target.parent().unwrap_or(target).to_path_buf();
    let numbered = move |n: u32| folder.join(format!("{stem} ({n}){ending}"));
    std::iter::once(target.to_path_buf()).chain((2..=u32::MAX).map(numbered))
}

fn md5_of(path: &Path) -> io::Result<String> {
    md5_hex(&mut File::open(path)?)
}

/// The MD5 of all that `reader` gives, as Drive writes it.
fn md5_hex(reader: &mut impl io::Read) -> io::Result<String> {
    let mut summing = Summing(Md5::new());
    io::copy(reader, &mut summing)?;
    Ok(hex(&summing.0.finalize()))
}

/// A hasher that can be copied into.
struct Summing(Md5);

impl Write for Summing {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.update(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
        out.extend(char::from_digit(u32::from(byte >> 4), 16));
        out.extend(char::from_digit(u32::from(byte & 15), 16));
        out
    })
}

/// Renames the finished download to a name nothing else holds.
fn place(partial: &Path, target: &Path) -> Result<PathBuf, Failure> {
    let free = names(target).find(|candidate| !candidate.exists());
    let free = free.ok_or_else(|| Failure::Io("no free name".into()))?;
    fs::rename(partial, &free)?;
    Ok(free)
}

struct Hashing<'a> {
    file: File,
    md5: Md5,
    bytes: u64,
    /// Whether the user stopped the download, which refuses the rest.
    stop: &'a AtomicBool,
}

impl Write for Hashing<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("stopped"));
        }
        let written = self.file.write(buffer)?;
        self.md5.update(buffer.get(..written).unwrap_or_default());
        self.bytes += u64::saturating_from(written);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Hashing<'_> {
    /// Checks that all arrived, and gives its MD5.
    fn finish(self, expected: &RemoteFile) -> Result<String, Failure> {
        if expected.size.is_some_and(|size| size != self.bytes) {
            return Err(Failure::Format(format!(
                "got {} bytes, Drive said {}",
                self.bytes,
                expected.size.unwrap_or(0)
            )));
        }
        let got = hex(&self.md5.finalize());
        if expected.md5.as_ref().is_some_and(|md5| *md5 != got) {
            return Err(Failure::Format("the download does not match Drive's checksum".into()));
        }
        self.file.sync_all()?;
        if let Some(modified) = expected.modified {
            self.file.set_modified(modified)?;
        }
        Ok(got)
    }
}

#[cfg(test)]
mod tests;
