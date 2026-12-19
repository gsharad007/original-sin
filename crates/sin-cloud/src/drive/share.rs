//! Sharing a Drive folder with people by their addresses, and putting the
//! app's copies in Drive's bin.

use serde::Deserialize;

use super::{Drive, FILES};
use crate::http::{Failure, Request, encode};

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    #[expect(dead_code, reason = "only that Drive answered is needed")]
    id: String,
}

impl Drive<'_> {
    /// Shares the folder with someone by address, to look at or also to
    /// add photos to; Google tells them by email.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses the share or cannot be reached.
    pub fn share_with(
        &mut self,
        folder: &str,
        address: &str,
        can_add: bool,
    ) -> Result<(), Failure> {
        let url = format!(
            "{FILES}/{}/permissions?sendNotificationEmail=true&supportsAllDrives=true&fields=id",
            encode(folder)
        );
        let role = if can_add { "writer" } else { "reader" };
        let body = serde_json::json!({ "type": "user", "role": role, "emailAddress": address });
        self.answer::<Answer>(&Request::json(url, body.to_string())).map(drop)
    }

    /// Puts a file the app made in Drive's bin, where it stays for 30 days.
    /// One already gone is no matter.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn bin(&mut self, id: &str) -> Result<(), Failure> {
        let url = format!("{FILES}/{}?supportsAllDrives=true&fields=id", encode(id));
        let body = serde_json::json!({ "trashed": true });
        match self.answer::<Answer>(&Request::patch(url, body.to_string())) {
            Err(Failure::Status(404, _)) => Ok(()),
            other => other.map(drop),
        }
    }
}

#[cfg(test)]
mod tests;
