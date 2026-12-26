//! Whom a shared album's Drive folder is shared with, made to match whom
//! the album is for.

use sin_catalog::shares::{Grant, Share};
use sin_cloud::drive::Drive;
use sin_cloud::drive::share::Permission;
use sin_cloud::http::Failure;

use crate::app::library::family::Update;

/// Shares the folder with those it should be, and no longer with those it
/// should not; what could not be done is told, and tried again next time.
pub(super) fn settle(drive: &mut Drive<'_>, share: &mut Share, update: &mut Update) {
    if !(share.unwanted().is_empty() && share.outdated().is_empty()) {
        match drive.shared_with(&share.folder) {
            Ok(there) => Settling { drive, share, there, update }.settle(),
            Err(why) => update.failed.push(format!("changing who it is shared with: {why}")),
        }
    }
    tell(drive, share, update);
}

/// Shares the folder with each person not yet told; Google emails them.
fn tell(drive: &mut Drive<'_>, share: &mut Share, update: &mut Update) {
    for address in share.untold() {
        match drive.share_with(&share.folder, &address, share.can_add) {
            Ok(id) => share.granted(&address, Grant { id, can_add: share.can_add }),
            Err(why) => update.failed.push(format!("sharing with {address}: {why}")),
        }
    }
}

/// A folder whose people are being changed, and whom Drive says it is
/// shared with.
struct Settling<'a, 't> {
    drive: &'a mut Drive<'t>,
    share: &'a mut Share,
    there: Vec<Permission>,
    update: &'a mut Update,
}

impl Settling<'_, '_> {
    fn settle(&mut self) {
        for address in self.share.unwanted() {
            self.take_off(&address);
        }
        for address in self.share.outdated() {
            self.change(&address);
        }
    }

    /// Someone's permission in Drive. Google may name them by another
    /// address than the one written, so its id finds them first.
    fn find(&self, address: &str) -> Option<Permission> {
        let id = self.share.grants.get(address).map(|grant| grant.id.as_str());
        let by_id = self.there.iter().find(|one| Some(one.id.as_str()) == id);
        by_id.or_else(|| self.there.iter().find(|one| one.address == address)).cloned()
    }

    fn take_off(&mut self, address: &str) {
        let Some(one) = self.find(address) else {
            self.gone(address);
            return;
        };
        match self.drive.unshare(&self.share.folder, &one.id) {
            Ok(()) => self.share.revoke(address),
            Err(why) => self.failed(&format!("no longer sharing with {address}: {why}")),
        }
    }

    /// Notes someone Drive no longer lists, as when they were taken off
    /// there; if Drive never said which of its people they are, that is
    /// told.
    fn gone(&mut self, address: &str) {
        if self.share.grants.get(address).is_none_or(|grant| grant.id.is_empty()) {
            self.not_found(address);
        }
        self.share.revoke(address);
    }

    /// Lets someone add photos, or no longer.
    fn change(&mut self, address: &str) {
        let one = self.find(address);
        if one.is_none() {
            self.not_found(address);
        }
        match one.map_or_else(|| Ok(String::new()), |one| self.let_add(one)) {
            Ok(id) => self.share.granted(address, Grant { id, can_add: self.share.can_add }),
            Err(why) => self.failed(&format!("changing what {address} may do: {why}")),
        }
    }

    /// Lets them do what the share says, giving their permission's id.
    fn let_add(&mut self, one: Permission) -> Result<String, Failure> {
        if one.can_add != self.share.can_add {
            self.drive.let_add(&self.share.folder, &one.id, self.share.can_add)?;
        }
        Ok(one.id)
    }

    fn not_found(&mut self, address: &str) {
        self.failed(&format!(
            "Google Drive does not list {address} among those the folder is shared with; check there"
        ));
    }

    fn failed(&mut self, what: &str) {
        self.update.failed.push(format!("{}: {what}", self.update.name));
    }
}
