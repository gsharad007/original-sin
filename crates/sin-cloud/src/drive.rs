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

const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const ABOUT: &str =
    "https://www.googleapis.com/drive/v3/about?fields=user(displayName,emailAddress)";
const FOLDER: &str = "application/vnd.google-apps.folder";
const FIELDS: &str = "nextPageToken,files(id,name,mimeType,size,md5Checksum,modifiedTime)";
const MEDIA_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "hif", "avif",
    "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef", "srw",
    "x3f", "mp4", "mov", "m4v", "avi", "mts", "m2ts", "3gp", "mkv", "webm", "wmv", "mpg", "mpeg",
];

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
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    mime_type.starts_with("image/")
        || mime_type.starts_with("video/")
        || (!mime_type.starts_with("application/vnd.google-apps.")
            && MEDIA_EXTENSIONS.contains(&extension.as_str()))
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

    /// Downloads `files` below `into`; `report` hears after each one.
    pub fn download(
        &mut self,
        files: &[RemoteFile],
        into: &Path,
        stop: &AtomicBool,
        report: &dyn Fn(usize, &Fetched),
    ) -> Vec<Fetched> {
        let mut outcomes = Vec::with_capacity(files.len());
        for (done, file) in files.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let outcome = self.download_one(file, into);
            report(done + 1, &outcome);
            outcomes.push(outcome);
        }
        outcomes
    }

    fn download_one(&mut self, file: &RemoteFile, into: &Path) -> Fetched {
        let target = into.join(&file.relative);
        match already_here(&target, file) {
            Ok(true) => return Fetched::AlreadyHere(target),
            Ok(false) => {}
            Err(e) => return Fetched::Failed(target, e.to_string()),
        }
        match self.save(file, &target) {
            Ok(saved) => Fetched::Saved(saved),
            Err(failure) => Fetched::Failed(target, failure.to_string()),
        }
    }

    fn save(&mut self, file: &RemoteFile, target: &Path) -> Result<PathBuf, Failure> {
        let folder = target.parent().unwrap_or(target);
        fs::create_dir_all(folder)?;
        let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let partial = folder.join(format!(".{name}.partial"));
        let url = format!("{FILES}/{}?alt=media&supportsAllDrives=true", encode(&file.id));
        let written = self.stream_into(&url, &partial, file);
        let placed = written.and_then(|()| place(&partial, folder, &name));
        if placed.is_err() {
            drop(fs::remove_file(&partial));
        }
        placed
    }

    fn stream_into(&mut self, url: &str, partial: &Path, file: &RemoteFile) -> Result<(), Failure> {
        let mut sink = Hashing { file: File::create(partial)?, md5: Md5::new(), bytes: 0 };
        let request = self.authorised(url)?;
        match self.transport.stream(&request, &mut sink) {
            Err(Failure::Status(401, _)) => {
                self.session.renew(self.transport)?;
                self.transport.stream(&self.authorised(url)?, &mut sink)?;
            }
            other => {
                other?;
            }
        }
        sink.finish(file)
    }
}

fn already_here(target: &Path, file: &RemoteFile) -> io::Result<bool> {
    if !target.is_file() {
        return Ok(false);
    }
    if file.size.is_some_and(|size| fs::metadata(target).map(|m| m.len()).ok() != Some(size)) {
        return Ok(false);
    }
    match &file.md5 {
        Some(expected) => Ok(&md5_of(target)? == expected),
        None => Ok(file.size.is_some()),
    }
}

fn md5_of(path: &Path) -> io::Result<String> {
    let mut hasher = Md5::new();
    io::copy(&mut File::open(path)?, &mut hasher)?;
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
        out.extend(char::from_digit(u32::from(byte >> 4), 16));
        out.extend(char::from_digit(u32::from(byte & 15), 16));
        out
    })
}

/// Renames the finished download to a name nothing else holds.
fn place(partial: &Path, folder: &Path, name: &str) -> Result<PathBuf, Failure> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    let free = std::iter::once(folder.join(name))
        .chain((2..=u32::MAX).map(|n| folder.join(format!("{stem} ({n}){dot}{extension}"))))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| Failure::Io("no free name".into()))?;
    fs::rename(partial, &free)?;
    Ok(free)
}

struct Hashing {
    file: File,
    md5: Md5,
    bytes: u64,
}

impl Write for Hashing {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.file.write(buffer)?;
        self.md5.update(buffer.get(..written).unwrap_or_default());
        self.bytes += u64::saturating_from(written);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Hashing {
    fn finish(self, expected: &RemoteFile) -> Result<(), Failure> {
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
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oauth::{Client, Tokens};
    use crate::testing::Script;

    const HELLO_MD5: &str = "5d41402abc4b2a76b9719d911017c592";

    fn session() -> Session {
        let tokens = Tokens {
            access_token: "t".into(),
            refresh_token: Some("r".into()),
            expires_in: Some(3600),
        };
        Session::new(Client::default(), tokens)
    }

    fn remote(id: &str, relative: &str, md5: Option<&str>) -> RemoteFile {
        RemoteFile {
            id: id.into(),
            relative: relative.into(),
            size: Some(5),
            md5: md5.map(str::to_owned),
            modified: None,
        }
    }

    #[test]
    fn folder_links_give_their_ids() {
        let id = "1AbCdEfGhIjKlMnOp_-q";
        assert_eq!(
            folder_id(&format!("https://drive.google.com/drive/folders/{id}?usp=sharing")),
            Some(id.into())
        );
        assert_eq!(
            folder_id(&format!("https://drive.google.com/drive/u/0/folders/{id}")),
            Some(id.into())
        );
        assert_eq!(
            folder_id(&format!("https://drive.google.com/open?id={id}&x=1")),
            Some(id.into())
        );
        assert_eq!(folder_id(id), Some(id.into()));
        assert_eq!(folder_id("  "), Some("root".into()));
        assert_eq!(folder_id("My Drive"), Some("root".into()));
        assert_eq!(folder_id("https://example.com/nothing"), None);
    }

    #[test]
    fn only_photos_and_videos_count() {
        assert!(is_media("image/jpeg", "a.jpg"));
        assert!(is_media("video/mp4", "clip"));
        assert!(is_media("application/octet-stream", "raw.CR2"));
        assert!(!is_media("application/pdf", "doc.pdf"));
        assert!(!is_media("application/vnd.google-apps.document", "notes.jpg"));
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("a/b:c*?.jpg"), "a_b_c__.jpg");
        assert_eq!(safe_name("trailing. "), "trailing");
        assert_eq!(safe_name(".."), "_");
        assert_eq!(safe_name("  "), "_");
    }

    #[test]
    fn listing_walks_folders_and_pages() {
        let script = Script::new(&[
            ("pageToken=p2", r#"{"files":[{"id":"v","name":"clip.mp4","mimeType":"video/mp4"}]}"#),
            (
                "%27sub%27",
                r#"{"files":[{"id":"x","name":"deep.jpg","mimeType":"image/jpeg","size":"5","md5Checksum":"ABC","modifiedTime":"2020-01-02T03:04:05.000Z"}]}"#,
            ),
            (
                "%27root%27",
                r#"{"nextPageToken":"p2","files":[{"id":"sub","name":"Trip","mimeType":"application/vnd.google-apps.folder"},{"id":"d","name":"doc.pdf","mimeType":"application/pdf"},{"id":"root","name":"loop","mimeType":"application/vnd.google-apps.folder"}]}"#,
            ),
        ]);
        let mut drive = Drive::new(&script, session());
        let found = drive.list_media("root", &AtomicBool::new(false)).expect("list");
        let paths: Vec<_> = found.iter().map(|f| f.relative.clone()).collect();
        assert_eq!(paths, [PathBuf::from("Trip/deep.jpg"), PathBuf::from("clip.mp4")]);
        assert_eq!(found[0].md5.as_deref(), Some("abc"));
        assert!(found[0].modified.is_some());
        assert!(script.sent().iter().all(|r| r.bearer.as_deref() == Some("t")));
    }

    #[test]
    fn listing_can_be_stopped() {
        let script = Script::new(&[]);
        let mut drive = Drive::new(&script, session());
        assert_eq!(drive.list_media("root", &AtomicBool::new(true)), Err(Failure::Cancelled));
    }

    #[test]
    fn who_names_the_account() {
        let script = Script::new(&[(
            "/about",
            r#"{"user":{"displayName":"Ann","emailAddress":"ann@example.com"}}"#,
        )]);
        assert_eq!(Drive::new(&script, session()).who(), Ok("Ann (ann@example.com)".to_owned()));
        let broken = Script::new(&[("/about", "nope")]);
        assert!(matches!(Drive::new(&broken, session()).who(), Err(Failure::Format(_))));
    }

    #[test]
    fn downloads_never_overwrite_and_keep_drive_dates() {
        let folder = tempfile::tempdir().expect("temp");
        fs::create_dir_all(folder.path().join("Trip")).expect("mkdir");
        fs::write(folder.path().join("Trip/a.jpg"), b"other").expect("seed");
        let script = Script::new(&[("files/good", "hello")]);
        let mut file = remote("good", "Trip/a.jpg", Some(HELLO_MD5));
        file.modified = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_hours(300_000));
        let heard = std::sync::Mutex::new(0);
        let report = |done: usize, _: &Fetched| *heard.lock().expect("lock") = done;
        let stop = AtomicBool::new(false);
        let files = [file];
        let outcomes =
            Drive::new(&script, session()).download(&files, folder.path(), &stop, &report);
        let saved = folder.path().join("Trip/a (2).jpg");
        assert_eq!(outcomes, [Fetched::Saved(saved.clone())]);
        assert_eq!(fs::read(folder.path().join("Trip/a.jpg")).expect("read"), b"other");
        assert_eq!(*heard.lock().expect("lock"), 1);
        assert_eq!(fs::metadata(saved).and_then(|m| m.modified()).ok(), files[0].modified);
    }

    #[test]
    fn corrupt_downloads_leave_nothing_behind() {
        let folder = tempfile::tempdir().expect("temp");
        let script = Script::new(&[("files/bad", "hellx")]);
        let files = [remote("bad", "b.jpg", Some(HELLO_MD5))];
        let stop = AtomicBool::new(false);
        let outcomes =
            Drive::new(&script, session()).download(&files, folder.path(), &stop, &|_, _| ());
        assert!(matches!(&outcomes[0], Fetched::Failed(_, why) if why.contains("checksum")));
        assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 0);
    }

    #[test]
    fn files_already_here_are_skipped() {
        let folder = tempfile::tempdir().expect("temp");
        fs::write(folder.path().join("a.jpg"), b"hello").expect("seed");
        fs::write(folder.path().join("n.jpg"), b"hello").expect("seed");
        let script = Script::new(&[]);
        let files = [remote("a", "a.jpg", Some(HELLO_MD5)), remote("n", "n.jpg", None)];
        let outcomes = Drive::new(&script, session()).download(
            &files,
            folder.path(),
            &AtomicBool::new(false),
            &|_, _| (),
        );
        assert!(outcomes.iter().all(|o| matches!(o, Fetched::AlreadyHere(_))));
        assert_eq!(script.sent(), Vec::<Request>::new());
    }

    #[test]
    fn short_downloads_and_stops_are_reported() {
        let folder = tempfile::tempdir().expect("temp");
        let script = Script::new(&[("files/s", "hel"), ("files/gone", "!404")]);
        let files = [remote("s", "s.jpg", None), remote("gone", "g.jpg", None)];
        let outcomes = Drive::new(&script, session()).download(
            &files,
            folder.path(),
            &AtomicBool::new(false),
            &|_, _| (),
        );
        assert!(matches!(&outcomes[0], Fetched::Failed(_, why) if why.contains("3 bytes")));
        assert!(matches!(&outcomes[1], Fetched::Failed(_, why) if why.contains("404")));
        let stopped = Drive::new(&script, session()).download(
            &files,
            folder.path(),
            &AtomicBool::new(true),
            &|_, _| (),
        );
        assert_eq!(stopped, Vec::<Fetched>::new());
    }

    #[test]
    fn an_expired_token_is_renewed_once() {
        let script = Script::new(&[
            ("oauth2", r#"{"access_token":"new","expires_in":3600}"#),
            ("/about", "!401"),
        ]);
        let mut drive = Drive::new(&script, session());
        assert!(matches!(drive.who(), Err(Failure::Status(401, _))));
        let bearers: Vec<_> = script.sent().iter().filter_map(|r| r.bearer.clone()).collect();
        assert_eq!(bearers, ["t", "new"]);
        assert_eq!(drive.into_session().refresh_token(), Some("r"));
    }
}
