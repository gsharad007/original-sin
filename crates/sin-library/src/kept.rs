//! What the library learns about photos and keeps in its cache folder.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sin_core::ContentHash;
use sin_engine::{Cancel, Cancelled};

use crate::files::replace;

/// Something learned about photos and kept as one text file in the cache
/// folder, so it need not be worked out again.
pub trait Kept: Sized {
    /// The file's name in the cache folder.
    const FILE: &'static str;

    /// What a file's text holds; a line that cannot be read is left out.
    #[must_use]
    fn read(text: &str) -> Self;

    /// The text the file is to hold.
    ///
    /// # Errors
    ///
    /// Fails when the text cannot be formatted.
    fn text(&self) -> Result<String, fmt::Error>;

    /// What was kept in the cache folder, or nothing when it is not there
    /// yet.
    #[must_use]
    fn load(cache: &Path) -> Self {
        Self::read(&fs::read_to_string(cache.join(Self::FILE)).unwrap_or_default())
    }

    /// Writes what is known into the cache folder, in place of what was
    /// there.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    fn save(&self, cache: &Path) -> io::Result<()> {
        let text = self.text().map_err(io::Error::other)?;
        replace(&cache.join(Self::FILE), text.as_bytes())
    }
}

/// Works something out for every photo on every core, reporting how many
/// are done as it goes; a photo `look` gets nothing from is left out.
///
/// # Errors
///
/// Fails as soon as `cancel` is requested.
pub(crate) fn each_photo<T: Send>(
    photos: &[(PathBuf, ContentHash)],
    (cancel, report): (&Cancel, &(dyn Fn(usize, usize) + Sync)),
    look: impl Fn(&Path, ContentHash) -> Option<T> + Sync,
) -> Result<Vec<(ContentHash, T)>, Cancelled> {
    let counted = |done| report(done, photos.len());
    let found = each_counted(photos, (cancel, &counted), |_, (relative, content)| {
        look(relative, *content).map(|seen| (*content, seen))
    });
    let found: Vec<Option<(ContentHash, T)>> =
        found.into_iter().collect::<Option<_>>().ok_or(Cancelled)?;
    Ok(found.into_iter().flatten().collect())
}

/// Does `work` to every item, given its place in `items`, on every core,
/// reporting how many are done as it goes. The answers are in the order of
/// `items`; an item not started when `cancel` is requested has none.
pub(crate) fn each_counted<I: Sync, T: Send>(
    items: &[I],
    (cancel, report): (&Cancel, &(dyn Fn(usize) + Sync)),
    work: impl Fn(usize, &I) -> T + Sync,
) -> Vec<Option<T>> {
    let done = AtomicUsize::new(0);
    items
        .par_iter()
        .enumerate()
        .map(|(at, item)| {
            if cancel.is_requested() {
                return None;
            }
            let answer = work(at, item);
            report(done.fetch_add(1, Ordering::Relaxed) + 1);
            Some(answer)
        })
        .collect()
}
