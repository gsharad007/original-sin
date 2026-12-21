//! Map tiles, fetched once and kept on disk.
//!
//! The default server is OpenStreetMap's, whose policy asks for an honest User-Agent, a local cache
//! and no bulk downloading: this fetches only what the map shows.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sin_catalog::map::TileKey;

use crate::http::{Failure, Request, Transport};

/// OpenStreetMap's tile server, the default.
pub const OPENSTREETMAP: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
/// The credit OpenStreetMap's tiles need wherever they are shown.
pub const ATTRIBUTION: &str = "\u{a9} OpenStreetMap contributors";

/// A tile server and the folder its tiles are kept in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tiles {
    template: String,
    folder: PathBuf,
}

impl Tiles {
    /// Tiles from `template` (with `{z}`, `{x}` and `{y}`), cached below
    /// `cache`, in a folder of their own per server.
    #[must_use]
    pub fn new(template: &str, cache: &Path) -> Self {
        let template = if template.trim().is_empty() { OPENSTREETMAP } else { template.trim() };
        let digest = Sha256::digest(template.as_bytes());
        let tag = digest
            .iter()
            .take(4)
            .try_fold(String::new(), |mut tag, byte| write!(tag, "{byte:02x}").map(|()| tag))
            .unwrap_or_default();
        Self { template: template.to_owned(), folder: cache.join("tiles").join(tag) }
    }

    /// Where the tile is downloaded from.
    #[must_use]
    pub fn url(&self, key: TileKey) -> String {
        self.template
            .replace("{z}", &key.z.to_string())
            .replace("{x}", &key.x.to_string())
            .replace("{y}", &key.y.to_string())
    }

    /// Where the tile is kept on disk.
    #[must_use]
    pub fn path(&self, key: TileKey) -> PathBuf {
        self.folder.join(key.z.to_string()).join(key.x.to_string()).join(format!("{}.tile", key.y))
    }

    /// The tile's bytes, if it was downloaded before.
    #[must_use]
    pub fn cached(&self, key: TileKey) -> Option<Vec<u8>> {
        fs::read(self.path(key)).ok().filter(|bytes| !bytes.is_empty())
    }

    /// The tile's image bytes, from disk if fetched before.
    ///
    /// # Errors
    ///
    /// Fails when the tile cannot be downloaded or saved.
    pub fn fetch(&self, transport: &dyn Transport, key: TileKey) -> Result<Vec<u8>, Failure> {
        if let Some(bytes) = self.cached(key) {
            return Ok(bytes);
        }
        let bytes = transport.fetch(&Request::get(self.url(key)))?;
        let path = self.path(key);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let partial = path.with_extension("partial");
        fs::write(&partial, &bytes)?;
        fs::rename(&partial, &path)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Script;

    const KEY: TileKey = TileKey { z: 3, x: 4, y: 5 };

    #[test]
    fn urls_fill_the_template() {
        let tiles = Tiles::new("", Path::new("/c"));
        assert_eq!(tiles.url(KEY), "https://tile.openstreetmap.org/3/4/5.png");
        let other = Tiles::new("https://t.example/{z}-{x}-{y}", Path::new("/c"));
        assert_eq!(other.url(KEY), "https://t.example/3-4-5");
        assert_ne!(tiles.path(KEY), other.path(KEY));
    }

    #[test]
    fn a_tile_is_fetched_once() {
        let cache = tempfile::tempdir().expect("temp");
        let tiles = Tiles::new(OPENSTREETMAP, cache.path());
        let script = Script::new(&[]).with_bytes("/3/4/5", vec![1, 2, 3]);
        assert_eq!(tiles.fetch(&script, KEY), Ok(vec![1, 2, 3]));
        assert_eq!(tiles.fetch(&script, KEY), Ok(vec![1, 2, 3]));
        assert_eq!(script.sent().len(), 1);
        assert_eq!(tiles.cached(KEY), Some(vec![1, 2, 3]));
        assert!(tiles.fetch(&script, TileKey { z: 1, x: 0, y: 0 }).is_err());
    }
}
