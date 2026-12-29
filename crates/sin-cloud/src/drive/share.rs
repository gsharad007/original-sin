//! Sharing a Drive folder with people by their addresses, or no longer, and
//! putting the app's copies in Drive's bin.

use serde::Deserialize;

use super::{Drive, FILES};
use crate::http::{Failure, Request, encode};

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    next_page_token: Option<String>,
    #[serde(default)]
    permissions: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    email_address: String,
}

/// Someone a folder is shared with, other than its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permission {
    /// Drive's id for the permission.
    pub id: String,
    /// Their address, in small letters.
    pub address: String,
    /// Whether they may add files.
    pub can_add: bool,
}

impl From<Item> for Permission {
    fn from(Item { id, role, email_address }: Item) -> Self {
        let can_add = matches!(role.as_str(), "writer" | "fileOrganizer" | "organizer");
        Self { id, address: email_address.to_lowercase(), can_add }
    }
}

const fn role(can_add: bool) -> &'static str {
    if can_add { "writer" } else { "reader" }
}

/// Where a folder's permissions are, or the one of this id.
fn permissions(folder: &str, id: Option<&str>) -> String {
    let one = id.map(|id| format!("/{}", encode(id))).unwrap_or_default();
    format!("{FILES}/{}/permissions{one}?supportsAllDrives=true", encode(folder))
}

impl Drive<'_> {
    /// Shares the folder with someone by address, to look at or also to
    /// add photos to; Google tells them by email. Gives the permission's
    /// id.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses the share or cannot be reached.
    pub fn share_with(
        &mut self,
        folder: &str,
        address: &str,
        can_add: bool,
    ) -> Result<String, Failure> {
        let url = format!("{}&sendNotificationEmail=true&fields=id", permissions(folder, None));
        let role = role(can_add);
        let body = serde_json::json!({ "type": "user", "role": role, "emailAddress": address });
        self.answer::<Answer>(&Request::json(url, body.to_string())).map(|answer| answer.id)
    }

    /// Everyone the folder is shared with, but its owner.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn shared_with(&mut self, folder: &str) -> Result<Vec<Permission>, Failure> {
        let fields = encode("nextPageToken,permissions(id,role,emailAddress)");
        let url = format!("{}&pageSize=100&fields={fields}", permissions(folder, None));
        let mut found = self.permissions_at(&url)?;
        found.retain(|item| item.role != "owner");
        Ok(found.into_iter().map(Permission::from).collect())
    }

    fn permissions_at(&mut self, url: &str) -> Result<Vec<Item>, Failure> {
        let mut page: Page = self.json(url)?;
        let mut found = page.permissions;
        while let Some(next) = page.next_page_token {
            page = self.json(&format!("{url}&pageToken={}", encode(&next)))?;
            found.append(&mut page.permissions);
        }
        Ok(found)
    }

    /// Lets someone the folder is shared with add photos, or only look.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn let_add(&mut self, folder: &str, id: &str, can_add: bool) -> Result<(), Failure> {
        let url = format!("{}&fields=id", permissions(folder, Some(id)));
        let body = serde_json::json!({ "role": role(can_add) });
        self.answer::<Answer>(&Request::patch(url, body.to_string())).map(drop)
    }

    /// Stops sharing the folder with someone, by their permission's id.
    ///
    /// # Errors
    ///
    /// Fails when Drive refuses or cannot be reached.
    pub fn unshare(&mut self, folder: &str, id: &str) -> Result<(), Failure> {
        self.send(&Request::delete(permissions(folder, Some(id)))).map(drop)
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
