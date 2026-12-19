//! Photos this app wrote their details into, by request.
//!
//! Writing a photo's stars or tags into the file changes its bytes, and so
//! its hash, but it is still the same photo. Each new hash is kept here
//! with the photo's first one, which the scan then gives, so every cache,
//! the copies, the look-alikes and the merge ledger still know the photo.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sin_core::ContentHash;

const FILE: &str = "rewritten.tsv";

/// Each rewritten photo's hash now, with its first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rewritten {
    first: HashMap<ContentHash, ContentHash>,
}

fn file(folder: &Path) -> PathBuf {
    folder.join(FILE)
}

impl Rewritten {
    /// One line per rewrite: the hash now, then the first, apart by a tab.
    /// Broken lines are skipped.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let text = fs::read_to_string(file(folder)).unwrap_or_default();
        let pair = |line: &str| {
            let (now, first) = line.split_once('\t')?;
            Some((ContentHash::parse_hex(now)?, ContentHash::parse_hex(first)?))
        };
        Self { first: text.lines().filter_map(pair).collect() }
    }

    /// The photo's first hash: the one it had before this app wrote into
    /// it, or `content` if it never did.
    #[must_use]
    pub fn first(&self, content: ContentHash) -> ContentHash {
        self.first.get(&content).copied().unwrap_or(content)
    }

    /// Keeps that the photo first known as `first` now hashes to `now`, in
    /// the cache `folder`, before the photo is written.
    ///
    /// # Errors
    ///
    /// Fails when the cache folder or its file cannot be written.
    pub fn remember(folder: &Path, now: ContentHash, first: ContentHash) -> std::io::Result<()> {
        let mut rewritten = Self::load(folder);
        let first = rewritten.first(first);
        rewritten.first.insert(now, first);
        let text = rewritten
            .first
            .iter()
            .try_fold(String::new(), |mut text, (now, first)| {
                writeln!(text, "{now}\t{first}").map(|()| text)
            })
            .map_err(std::io::Error::other)?;
        fs::create_dir_all(folder)?;
        let partial = file(folder).with_extension("partial");
        fs::write(&partial, text)?;
        fs::rename(partial, file(folder))
    }
}

/// The hash the library knows a file's bytes by.
#[must_use]
pub fn hash_of(bytes: &[u8]) -> ContentHash {
    ContentHash::from_bytes(*blake3::hash(bytes).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(byte: u8) -> ContentHash {
        ContentHash::from_bytes([byte; 32])
    }

    #[test]
    fn a_rewritten_photo_keeps_its_first_hash_through_every_rewrite() {
        let folder = tempfile::tempdir().expect("temp");
        assert_eq!(Rewritten::load(folder.path()).first(hash(1)), hash(1));
        Rewritten::remember(folder.path(), hash(2), hash(1)).expect("kept");
        Rewritten::remember(folder.path(), hash(3), hash(2)).expect("kept again");
        let rewritten = Rewritten::load(folder.path());
        assert_eq!([rewritten.first(hash(2)), rewritten.first(hash(3))], [hash(1), hash(1)]);
        assert_eq!(rewritten.first(hash(9)), hash(9));
    }

    #[test]
    fn broken_lines_are_skipped_and_a_blocked_folder_fails() {
        let folder = tempfile::tempdir().expect("temp");
        let good = format!("{}\t{}", hash(2), hash(1));
        fs::write(file(folder.path()), format!("junk\n{}\tnothex\n{good}\n", hash(5)))
            .expect("written");
        let rewritten = Rewritten::load(folder.path());
        assert_eq!((rewritten.first.len(), rewritten.first(hash(2))), (1, hash(1)));
        let blocked = folder.path().join("a file");
        fs::write(&blocked, b"x").expect("file");
        assert!(Rewritten::remember(&blocked, hash(3), hash(1)).is_err());
        assert_eq!(hash_of(b"abc"), ContentHash::from_bytes(*blake3::hash(b"abc").as_bytes()));
    }
}
