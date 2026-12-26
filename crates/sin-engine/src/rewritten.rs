//! Photos an earlier version of this app wrote their details into.
//!
//! No photo is written into now. One that was has other bytes, and so
//! another hash, but it is still the same photo. Each new hash was kept
//! here with the photo's first one, which the scan then gives, so every
//! cache, the copies, the look-alikes and the merge ledger still know it.

use std::collections::HashMap;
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

    /// The photo's first hash: the one it had before this app once wrote into
    /// it, or `content` if it never did.
    #[must_use]
    pub fn first(&self, content: ContentHash) -> ContentHash {
        self.first.get(&content).copied().unwrap_or(content)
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
    fn a_rewritten_photo_is_known_by_its_first_hash_and_broken_lines_are_skipped() {
        let folder = tempfile::tempdir().expect("temp");
        assert_eq!(Rewritten::load(folder.path()).first(hash(1)), hash(1));
        let good = format!("{}\t{}", hash(2), hash(1));
        fs::write(file(folder.path()), format!("junk\n{}\tnothex\n{good}\n", hash(5)))
            .expect("written");
        let rewritten = Rewritten::load(folder.path());
        assert_eq!((rewritten.first.len(), rewritten.first(hash(2))), (1, hash(1)));
        assert_eq!(rewritten.first(hash(9)), hash(9));
        assert_eq!(hash_of(b"abc"), ContentHash::from_bytes(*blake3::hash(b"abc").as_bytes()));
    }
}
