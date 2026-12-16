//! Sending copies to Google Drive: a new folder, then each file into it,
//! checked against the MD5 that Drive works out for what it received.

use std::io;

use md5::{Digest, Md5};
use serde::Deserialize;

use super::{Drive, FOLDER, hex};
use crate::http::{Content, Failure, Request};

const CREATE: &str = "https://www.googleapis.com/drive/v3/files?fields=id";
const UPLOAD: &str =
    "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart&fields=id,md5Checksum";
const FOLDER_LINK: &str = "https://drive.google.com/drive/folders/";
/// How many times a file is sent before giving up, when the connection
/// drops or Google is busy.
const TRIES: u32 = 3;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Made {
    id: String,
    #[serde(default)]
    md5_checksum: Option<String>,
}

/// A file to send: its name in Drive and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    /// Its name in Drive.
    pub name: String,
    /// What it holds.
    pub content: Content,
}

/// Where a Drive folder opens in the browser.
#[must_use]
pub fn folder_link(id: &str) -> String {
    format!("{FOLDER_LINK}{id}")
}

impl Drive<'_> {
    /// Makes a folder at the top of My Drive and gives its id.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn make_folder(&mut self, name: &str) -> Result<String, Failure> {
        let metadata = serde_json::json!({ "name": name, "mimeType": FOLDER });
        let made: Made = self.answer(&Request::json(CREATE, metadata.to_string()))?;
        Ok(made.id)
    }

    /// Sends a file into `folder`, then checks that Drive's copy is the
    /// same, and gives the new file's id. A dropped connection or a busy
    /// server is tried again, after `pause` has been told which try failed.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read, Drive refuses it, or Drive's copy differs.
    pub fn upload(
        &mut self,
        folder: &str,
        file: &Upload,
        pause: &dyn Fn(u32),
    ) -> Result<String, Failure> {
        let sent = md5_of(&file.content)?;
        let metadata = serde_json::json!({ "name": file.name, "parents": [folder] }).to_string();
        let request = Request::related(UPLOAD, metadata, mime_of(&file.name), file.content.clone());
        let mut tries = 1;
        let made: Made = loop {
            match self.answer(&request) {
                Err(failure) if tries < TRIES && passing(&failure) => {
                    pause(tries);
                    tries += 1;
                }
                other => break other?,
            }
        };
        match made.md5_checksum {
            Some(theirs) if theirs.eq_ignore_ascii_case(&sent) => Ok(made.id),
            _ => Err(Failure::Format("Drive's copy is not the same as the file sent".to_owned())),
        }
    }

    /// The JSON answer to a request, in a sentence of its own when the
    /// sign-in does not allow adding files.
    pub(super) fn answer<T: for<'de> Deserialize<'de>>(
        &mut self,
        request: &Request,
    ) -> Result<T, Failure> {
        let body = self.send(request).map_err(|failure| match failure {
            Failure::Status(403, body) if body.to_ascii_lowercase().contains("insufficient") => {
                Failure::Status(403, NOT_ALLOWED.to_owned())
            }
            other => other,
        })?;
        serde_json::from_slice(&body).map_err(|e| Failure::Format(e.to_string()))
    }
}

const NOT_ALLOWED: &str = "this sign-in may not add files to Drive. Sign out under Import \u{203a} \
                            Google Drive and sign in again, allowing it to add files";

/// Failures that may pass if the file is sent again.
const fn passing(failure: &Failure) -> bool {
    matches!(failure, Failure::Network(_) | Failure::Status(429 | 500 | 502 | 503 | 504, _))
}

fn md5_of(content: &Content) -> Result<String, Failure> {
    let (_, mut reader) = content.open()?;
    let mut hasher = Md5::new();
    io::copy(&mut reader, &mut hasher)?;
    Ok(hex(&hasher.finalize()))
}

/// The media type Drive is told a file has, from its name.
fn mime_of(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let known = MIMES.iter().find(|(extensions, _)| extensions.contains(&extension.as_str()));
    known.map_or("application/octet-stream", |(_, mime)| mime)
}

/// The extensions of each kind of file Drive is told about.
const MIMES: [(&[&str], &str); 10] = [
    (&["jpg", "jpeg"], "image/jpeg"),
    (&["png"], "image/png"),
    (&["webp"], "image/webp"),
    (&["avif"], "image/avif"),
    (&["tif", "tiff"], "image/tiff"),
    (&["gif"], "image/gif"),
    (&["heic", "heif", "hif"], "image/heif"),
    (&["dng"], "image/x-adobe-dng"),
    (&["mp4", "m4v"], "video/mp4"),
    (&["mov"], "video/quicktime"),
];

#[cfg(test)]
mod tests;
