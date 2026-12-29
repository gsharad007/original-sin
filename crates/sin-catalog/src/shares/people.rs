//! Who a shared album is for, and what Drive has been told of them.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Share;

/// What Drive lets one person do with the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// Drive's id for the permission; empty if Drive named none.
    pub id: String,
    /// Whether they may add photos.
    pub can_add: bool,
}

impl Share {
    /// Shares the album with these people and no one else. Those left out
    /// are noted, so that an older copy of the record cannot bring them
    /// back.
    pub fn set_people(&mut self, people: BTreeSet<String>, can_add: bool) {
        self.removed.extend(self.people.difference(&people).cloned());
        self.removed.retain(|address| !people.contains(address));
        self.people = people;
        self.can_add = can_add;
    }

    /// The people the folder is not yet shared with.
    #[must_use]
    pub fn untold(&self) -> Vec<String> {
        self.people.difference(&self.told).cloned().collect()
    }

    /// The people the folder is still shared with who should not see it.
    #[must_use]
    pub fn unwanted(&self) -> Vec<String> {
        self.told.difference(&self.people).cloned().collect()
    }

    /// The people who see the folder, but may add photos when they should
    /// not or the other way round, or for whom that is not known.
    #[must_use]
    pub fn outdated(&self) -> Vec<String> {
        let right =
            |address: &str| self.grants.get(address).is_some_and(|g| g.can_add == self.can_add);
        self.people.intersection(&self.told).filter(|address| !right(address)).cloned().collect()
    }

    /// Notes that Drive shares the folder with someone.
    pub fn granted(&mut self, address: &str, grant: Grant) {
        self.revoked.remove(address);
        self.told.insert(address.to_owned());
        self.grants.insert(address.to_owned(), grant);
    }

    /// Notes that Drive no longer shares the folder with someone.
    pub fn revoke(&mut self, address: &str) {
        self.told.remove(address);
        self.grants.remove(address);
        self.revoked.insert(address.to_owned());
    }

    /// Takes in what the record came to say meanwhile, `now`: as
    /// [`Share::merge`], but who it is for, and what they may do, is only
    /// as it says now.
    pub fn catch_up(&mut self, now: Self) {
        let who = (now.people.clone(), now.removed.clone(), now.can_add);
        self.merge(now);
        (self.people, self.removed, self.can_add) = who;
    }

    /// Takes in whom another copy of the record names. Anyone either took
    /// off stays off, people may add photos only if both say so, and where
    /// the two differ on what Drive was told, this one is believed.
    pub(super) fn merge_people(&mut self, other: &Self) {
        self.can_add &= other.can_add;
        self.removed.extend(other.removed.iter().cloned());
        self.people.extend(other.people.iter().cloned());
        self.people.retain(|address| !self.removed.contains(address));
        self.merge_told(other);
    }

    fn merge_told(&mut self, other: &Self) {
        let left: Vec<String> = other.revoked.difference(&self.told).cloned().collect();
        self.told.extend(other.told.difference(&self.revoked).cloned());
        self.revoked.extend(left);
        let known = other.grants.clone().into_iter().chain(std::mem::take(&mut self.grants));
        self.grants = known.filter(|(address, _)| self.told.contains(address)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn grant(can_add: bool) -> Grant {
        Grant { id: "P".into(), can_add }
    }

    /// Shared with Ann and Bob, both told, neither to add photos.
    fn both() -> Share {
        let mut share = Share::new(people(&["ann", "bob"]), false);
        share.granted("ann", grant(false));
        share.granted("bob", grant(false));
        share
    }

    #[test]
    fn someone_taken_off_is_unwanted_until_drive_lets_them_go() {
        let mut share = both();
        assert_eq!((share.unwanted().len(), share.outdated().len()), (0, 0));
        share.set_people(people(&["ann"]), false);
        assert_eq!(share.unwanted(), ["bob"]);
        share.revoke("bob");
        assert!(share.unwanted().is_empty() && !share.grants.contains_key("bob"));
        share.set_people(people(&["ann", "bob"]), false);
        assert_eq!(share.untold(), ["bob"], "asked back, so told again");
    }

    #[test]
    fn what_people_may_do_is_brought_up_to_date() {
        let mut share = both();
        share.set_people(people(&["ann", "bob"]), true);
        assert_eq!(share.outdated(), ["ann", "bob"]);
        share.granted("ann", grant(true));
        assert_eq!(share.outdated(), ["bob"]);
        share.grants.clear();
        assert_eq!(share.outdated(), ["ann", "bob"], "not known for a record from before");
    }

    #[test]
    fn an_older_record_does_not_bring_back_someone_taken_off() {
        let mut share = both();
        share.set_people(people(&["ann"]), false);
        share.revoke("bob");
        let mut older = both();
        share.merge(older.clone());
        assert_eq!((&share.people, &share.told), (&people(&["ann"]), &people(&["ann"])));
        older.merge(share);
        assert_eq!(older.people, people(&["ann"]));
        assert_eq!(older.unwanted(), ["bob"], "taken off again, which does no harm");
    }

    #[test]
    fn someone_told_again_stays_told_beside_a_record_of_their_leaving() {
        let mut left = both();
        left.revoke("bob");
        let mut share = left.clone();
        share.granted("bob", grant(false));
        share.merge(left);
        assert!(share.untold().is_empty() && share.revoked.is_empty());
    }
}
