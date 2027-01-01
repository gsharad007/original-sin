use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sin_core::{ContentHash, Facts, MediaKind, UtcSecond, is_tucked_away};

use crate::clock::Changed;
use crate::listing::Item;
use crate::rewritten::Rewritten;

mod older;
mod record;
mod said;
mod shot;

use record::{Key, Record, facts_of, item_of, key_of, record_of, text_of};

/// 3 added the universal time videos give; 4 what photos say of
/// themselves; 5 left out clocks worked out rather than read; 6 the
/// identifier a Live Photo's picture and video share; 7 the dates of
/// photos whose details are broken in part; 8 how far into its second a
/// photo was taken; 9 how the camera was set; 10 what every raw file says,
/// where before only those that are plain TIFF were read, and how big its
/// picture is rather than the small copy in it; 11 how the camera spells
/// its name; 12 the clip a motion photo holds, and whether the picture is
/// whole; 13 when files changed to the nanosecond, where before only the
/// second was kept, and of a Takeout only what its files say of themselves.
const VERSION: u32 = 13;

#[derive(Deserialize)]
struct Stored {
    _version: u32,
    entries: Vec<(Key, Record)>,
}

#[derive(Debug, Default)]
pub(crate) struct Cache {
    entries: HashMap<Key, Record>,
    /// The version that kept it, if an older one.
    older: Option<u32>,
    /// Photos an earlier version wrote into, by their hash now.
    rewritten: Rewritten,
}

pub(crate) fn file_for(folder: &Path, root: &Path) -> PathBuf {
    let digest = blake3::hash(root.to_string_lossy().as_bytes());
    let hex = digest.to_hex();
    folder.join(format!("{}.scan", hex.get(..16).unwrap_or(&hex)))
}

impl Cache {
    pub(crate) fn load(file: Option<&Path>) -> Self {
        let bytes = file.and_then(|path| fs::read(path).ok()).unwrap_or_default();
        let version = postcard::take_from_bytes::<u32>(&bytes);
        let older = version.as_ref().ok().map(|(version, _)| *version).filter(|v| *v < VERSION);
        let entries = match version {
            Ok((VERSION, _)) => postcard::from_bytes::<Stored>(&bytes).ok().map(|s| s.entries),
            Ok((version, _)) => older::upgraded(version, &bytes),
            Err(_) => None,
        };
        let rewritten = file.and_then(Path::parent).map(Rewritten::load).unwrap_or_default();
        let entries = entries.map(|e| e.into_iter().collect()).unwrap_or_default();
        Self { entries, older, rewritten }
    }

    /// Whether an older version kept a photo without all that is read of it
    /// now.
    pub(crate) fn lacks_details(&self, item: &Item) -> bool {
        item.kind == MediaKind::Photo && self.older.is_some_and(|version| version < 12)
    }

    /// Whether an older version kept it, which took what a Takeout says of a
    /// file for what the file says.
    pub(crate) const fn is_mixed(&self) -> bool {
        self.older.is_some()
    }

    fn key(&self, item: &Item) -> Key {
        let key = key_of(item);
        let seconds = item.modified.map(|changed| changed.second().unix());
        if self.older.is_some() { Key { modified: seconds, ..key } } else { key }
    }

    /// Each file kept, that is still a photo or video, with its record.
    fn kept(&self) -> impl Iterator<Item = (Item, &Record)> {
        let changed = |time| match self.older {
            Some(_) => Changed::from_second(UtcSecond::from_unix(time)),
            None => Changed::from_nanos(time),
        };
        self.entries.iter().filter_map(move |(key, record)| {
            Some((item_of(key, key.modified.map(changed))?, record))
        })
    }

    /// The hash a photo is known by: its first, if an earlier version wrote into it.
    pub(crate) fn first(&self, content: ContentHash) -> ContentHash {
        self.rewritten.first(content)
    }

    pub(crate) fn lookup(&self, item: &Item) -> Option<Facts> {
        self.entries.get(&self.key(item)).map(|record| facts_of(item, record))
    }

    /// Every file kept, as it was when it was read.
    pub(crate) fn items(&self) -> Vec<(Item, Facts)> {
        let known = |(item, record): (Item, &Record)| {
            let modified = item.modified.map(Changed::second);
            let facts = Facts { modified, ..facts_of(&item, record) };
            (item, facts)
        };
        self.kept().map(known).collect()
    }

    /// Knows these files by where they are now, and says whether any was
    /// known. One an older version kept stays so.
    pub(crate) fn moved(&mut self, files: &[(PathBuf, PathBuf)]) -> bool {
        let to: HashMap<String, String> =
            files.iter().map(|(from, to)| (text_of(from), text_of(to))).collect();
        let is_known = |key: &Key| to.contains_key(&key.path);
        if self.older.is_some() || !self.entries.keys().any(is_known) {
            return false;
        }
        let entries = std::mem::take(&mut self.entries).into_iter();
        let renamed = entries.map(|(key, record)| match to.get(&key.path) {
            Some(path) => (Key { path: path.clone(), ..key }, record),
            None => (key, record),
        });
        self.entries = renamed.collect();
        true
    }

    /// With these files too; nothing to save if there are none, or if an older
    /// version kept the others.
    pub(crate) fn with(mut self, files: &[(Item, Facts)]) -> Option<Self> {
        let entries = files.iter().map(|(item, facts)| (key_of(item), record_of(facts)));
        self.entries.extend(entries);
        (self.older.is_none() && !files.is_empty()).then_some(self)
    }

    pub(crate) fn remembering(items: &[Item], facts: &[Facts]) -> Self {
        let by_path = items.iter().map(|item| (item.relative.as_path(), item));
        let by_path: HashMap<&Path, &Item> = by_path.collect();
        let entry = |f: &Facts| Some((key_of(by_path.get(f.path())?), record_of(f)));
        Self { entries: facts.iter().filter_map(entry).collect(), ..Self::default() }
    }

    /// With what `before` kept of the files that are tucked away, which
    /// browsing a library leaves out and the next scan reads.
    pub(crate) fn with_tucked(mut self, before: &Self) -> Self {
        let is_tucked = |key: &Key| is_tucked_away(Path::new(&key.path)) && before.older.is_none();
        let tucked = before.entries.iter().filter(|(key, _)| is_tucked(key));
        self.entries.extend(tucked.map(|(key, record)| (key.clone(), record.clone())));
        self
    }

    /// With what `before` kept of the files that are none of `only` nor in
    /// one of them; nothing to save if an older version kept that, which is
    /// better left as it is.
    pub(crate) fn beside(mut self, before: &Self, only: &[PathBuf]) -> Option<Self> {
        if only.is_empty() {
            return Some(self);
        }
        let is_other = |path: &str| !only.iter().any(|file| Path::new(path).starts_with(file));
        let others = before.entries.iter().filter(|(key, _)| is_other(&key.path));
        self.entries.extend(others.map(|(key, record)| (key.clone(), record.clone())));
        before.older.is_none().then_some(self)
    }

    /// Whether it holds the same as `before` did, which need not be kept over
    /// again.
    pub(crate) fn is_kept_in(&self, before: &Self) -> bool {
        before.older.is_none() && !self.entries.is_empty() && self.entries == before.entries
    }

    pub(crate) fn save(&self, file: &Path) -> std::io::Result<()> {
        let entries: Vec<(&Key, &Record)> = self.entries.iter().collect();
        let bytes = postcard::to_stdvec(&(VERSION, entries)).map_err(std::io::Error::other)?;
        crate::whole::write(file, &bytes)
    }
}

#[cfg(test)]
mod tests;
