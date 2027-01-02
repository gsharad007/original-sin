//! Albums shared with family through Google Drive folders.
//!
//! The record says what has gone each way. It is kept in the library as
//! JSON beside the albums, so every computer the library is on knows what
//! each shared album holds.

use std::collections::{BTreeMap, BTreeSet};

use std::mem::take;

use serde::{Deserialize, Serialize};

use crate::Moves;

mod people;

pub use people::Grant;

/// The shared albums, by album name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shares {
    #[serde(default)]
    albums: BTreeMap<String, Share>,
}

/// One album's Drive folder, who it is shared with, and what is in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    /// The Drive folder's id; empty until it is made.
    #[serde(default)]
    pub folder: String,
    /// The addresses it is shared with.
    #[serde(default)]
    pub people: BTreeSet<String>,
    /// Whether they may add photos to it.
    #[serde(default)]
    pub can_add: bool,
    /// The addresses Drive has shared the folder with, so each is told
    /// once.
    #[serde(default)]
    pub told: BTreeSet<String>,
    /// What Drive lets each of them do, where that is known.
    #[serde(default)]
    pub grants: BTreeMap<String, Grant>,
    /// Addresses it was shared with and no longer is meant for.
    #[serde(default)]
    pub removed: BTreeSet<String>,
    /// Addresses Drive no longer shares the folder with.
    #[serde(default)]
    pub revoked: BTreeSet<String>,
    /// Copies sent, by the photo's path in the library.
    #[serde(default)]
    pub sent: BTreeMap<String, Sent>,
    /// Photos others added, by their Drive id: where they were saved in
    /// the library.
    #[serde(default)]
    pub received: BTreeMap<String, String>,
    /// Copies of ours, by id, replaced but not yet put in the bin.
    #[serde(default)]
    pub stale: BTreeSet<String>,
}

/// A copy in the Drive folder: its id, and how it was made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// Drive's ID for the copy.
    pub id: String,
    /// How the copy was made, to tell when it is out of date.
    pub look: String,
}

/// A photo in an album: its path in the library, and how a copy of it
/// would be made now (its edits, turn, details and the copy's settings).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The photo's path in the library, with `/`.
    pub key: String,
    /// How a copy of it would be made now.
    pub look: String,
}

/// What bringing a shared album up to date does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Photos to send, by path: new to the album, changed since they were
    /// sent, or whose copy has gone from the folder.
    pub send: Vec<String>,
    /// Copies to put in Drive's bin: of photos taken out of the album, or
    /// changed since they were sent.
    pub remove: Vec<String>,
    /// Files others put in the folder, by id, to bring into the library.
    pub fetch: Vec<String>,
}

impl Shares {
    /// The shares written as JSON; none if the text is not that.
    #[must_use]
    pub fn from_json(text: &str) -> Self {
        Self::read(text).unwrap_or_default()
    }

    /// The shared albums the text holds, or nothing when it cannot be read.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// The shares as JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// The name of each album shared, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.albums.keys().map(String::as_str)
    }

    /// How the album of this name is shared, if it is.
    #[must_use]
    pub fn get(&self, album: &str) -> Option<&Share> {
        self.albums.get(album)
    }

    /// Records how the album of this name is shared, replacing what was
    /// there.
    pub fn set(&mut self, album: &str, share: Share) {
        self.albums.insert(album.to_owned(), share);
    }

    /// Whether no album is shared.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.albums.is_empty()
    }

    /// Keeps a renamed album shared.
    pub fn rename(&mut self, from: &str, to: &str) {
        if let Some(share) = self.albums.remove(from) {
            self.albums.insert(to.to_owned(), share);
        }
    }

    /// Stops keeping the album up to date; its folder stays in Drive.
    pub fn stop(&mut self, album: &str) -> Option<Share> {
        self.albums.remove(album)
    }

    /// Follows photos to their new paths, so that they are neither sent again
    /// nor sent back to who added them.
    pub fn follow(&mut self, moves: &Moves) {
        self.albums.values_mut().for_each(|share| share.follow(moves));
    }

    /// Takes in another copy of the record, such as one a sync service
    /// kept when two computers changed it at once: nothing either knew of
    /// is lost, and where both name a copy, this one's is kept.
    pub fn merge(&mut self, other: Self) {
        for (album, theirs) in other.albums {
            match self.albums.get_mut(&album) {
                Some(ours) => ours.merge(theirs),
                None => drop(self.albums.insert(album, theirs)),
            }
        }
    }
}

impl Share {
    /// A share not yet made, with these people.
    #[must_use]
    pub fn new(people: BTreeSet<String>, can_add: bool) -> Self {
        Self { people, can_add, ..Self::default() }
    }

    /// What to do to bring the folder, whose files are `there` by id, up to
    /// date with the album's `members`. Photos that came from the folder
    /// are never sent back to it.
    #[must_use]
    pub fn plan(&self, members: &[Member], there: &BTreeSet<String>) -> Plan {
        let mut plan = self.sending(members, there);
        let kept: BTreeSet<&str> = members.iter().map(|member| member.key.as_str()).collect();
        let gone = self
            .sent
            .iter()
            .filter(|(key, sent)| !kept.contains(key.as_str()) && there.contains(&sent.id));
        plan.remove.extend(gone.map(|(_, sent)| sent.id.clone()));
        plan.remove.extend(self.stale.iter().filter(|id| there.contains(*id)).cloned());
        let ours: BTreeSet<&str> = self.sent.values().map(|sent| sent.id.as_str()).collect();
        let theirs = there.iter().filter(|id| {
            !ours.contains(id.as_str())
                && !self.stale.contains(id.as_str())
                && !self.received.contains_key(id.as_str())
        });
        plan.fetch = theirs.cloned().collect();
        plan
    }

    /// The copies of a plan to put in the bin once its photos were sent:
    /// all but those whose replacement could not be.
    #[must_use]
    pub fn replaced(&self, plan: &Plan) -> Vec<String> {
        let sent = plan.send.iter().filter_map(|key| self.sent.get(key));
        let live: BTreeSet<&str> = sent.map(|sent| sent.id.as_str()).collect();
        plan.remove.iter().filter(|id| !live.contains(id.as_str())).cloned().collect()
    }

    /// The photos to send, and the copies they replace.
    fn sending(&self, members: &[Member], there: &BTreeSet<String>) -> Plan {
        let came: BTreeSet<&str> = self.received.values().map(String::as_str).collect();
        let mut plan = Plan::default();
        for member in members.iter().filter(|member| !came.contains(member.key.as_str())) {
            match self.sent.get(&member.key) {
                Some(sent) if there.contains(&sent.id) && sent.look == member.look => {}
                Some(sent) if there.contains(&sent.id) => {
                    plan.send.push(member.key.clone());
                    plan.remove.push(sent.id.clone());
                }
                _ => plan.send.push(member.key.clone()),
            }
        }
        plan
    }

    /// Notes a copy sent. One it replaces that could not be put in the
    /// bin is kept as stale, to be binned next time and never fetched.
    pub fn sent_copy(&mut self, key: &str, id: &str, look: &str) {
        let new = Sent { id: id.to_owned(), look: look.to_owned() };
        if let Some(old) = self.sent.insert(key.to_owned(), new).filter(|old| old.id != id) {
            self.stale.insert(old.id);
        }
    }

    /// Follows photos to their new paths, whether they were sent or received.
    pub fn follow(&mut self, moves: &Moves) {
        let went = self.sent.extract_if(.., |key, _| moves.to(key).is_some());
        for (from, sent) in went.collect::<Vec<_>>() {
            let to = moves.to(&from).unwrap_or(&from);
            self.sent_copy(to, &sent.id, &sent.look);
        }
        for key in self.received.values_mut() {
            moves.to(key).into_iter().for_each(|to| key.clone_from(to));
        }
    }

    /// Notes a copy put in the bin.
    pub fn removed(&mut self, id: &str) {
        self.sent.retain(|_, sent| sent.id != id);
        self.stale.remove(id);
    }

    /// Notes a file brought into the library from the folder.
    pub fn received_file(&mut self, id: &str, key: &str) {
        self.received.insert(id.to_owned(), key.to_owned());
    }

    /// Forgets copies of photos no longer in the album that are no longer
    /// in the folder either.
    pub fn forget_gone(&mut self, members: &[Member], there: &BTreeSet<String>) {
        let kept: BTreeSet<&str> = members.iter().map(|member| member.key.as_str()).collect();
        self.sent.retain(|key, sent| kept.contains(key.as_str()) || there.contains(&sent.id));
        self.stale.retain(|id| there.contains(id));
    }

    /// Takes in another copy of this album's record: the people, who was
    /// told and what was received are joined, and where both name a copy
    /// of a photo this one's is kept and the other's is stale. People
    /// may add photos only if both say so.
    pub fn merge(&mut self, other: Self) {
        self.merge_people(&other);
        if self.folder.is_empty() {
            self.folder = other.folder;
        }
        self.received = other.received.into_iter().chain(take(&mut self.received)).collect();
        self.stale.extend(other.stale);
        self.take_copies(other.sent);
    }

    /// Takes in the copies another record names. Where both name a copy of
    /// the same photo, as when two computers each sent one, this one's is
    /// kept and the other's is stale, to be binned and never fetched; a
    /// copy this record still names is never stale.
    fn take_copies(&mut self, sent: BTreeMap<String, Sent>) {
        for (key, theirs) in sent {
            match self.sent.get(&key) {
                Some(ours) if ours.id != theirs.id => drop(self.stale.insert(theirs.id)),
                Some(_) => {}
                None => drop(self.sent.insert(key, theirs)),
            }
        }
        let live: BTreeSet<&str> = self.sent.values().map(|sent| sent.id.as_str()).collect();
        self.stale.retain(|id| !live.contains(id.as_str()));
    }
}

#[cfg(test)]
mod tests;
