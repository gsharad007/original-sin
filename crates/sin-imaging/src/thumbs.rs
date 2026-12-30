//! The thumbnail cache on disk: how much it holds, and keeping it in limits.
//!
//! Thumbnails of photos the library no longer has go first, oldest first;
//! the library's own go only when the cache is over the limit itself.

use std::collections::HashSet;
use std::fs;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sin_core::ContentHash;

/// The folder of the cache the thumbnails are in.
pub(crate) const FOLDER: &str = "thumbnails";
/// Where thumbnails were kept before photos were turned into sRGB: they
/// show the old colours, so they go.
const BEFORE: &str = "thumbs";
/// What a thumbnail takes on disk when there are none yet to go by.
const TYPICAL_BYTES: u64 = 17 * 1024;
/// A thumbnail used again within this long is not marked again.
const FRESH: Duration = Duration::from_hours(1);

/// How much the cache holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// How many thumbnails.
    pub files: usize,
    /// How many bytes they take.
    pub bytes: u64,
}

impl Usage {
    /// What one thumbnail takes on average.
    #[must_use]
    pub fn typical(self) -> u64 {
        u64::try_from(self.files)
            .ok()
            .filter(|&files| files > 0)
            .map_or(TYPICAL_BYTES, |files| self.bytes / files)
    }

    /// How many more thumbnails fit under `limit`.
    #[must_use]
    pub fn room(self, limit: u64) -> usize {
        let room = limit.saturating_sub(self.bytes) / self.typical().max(1);
        usize::try_from(room).unwrap_or(usize::MAX)
    }
}

struct Kept {
    path: PathBuf,
    bytes: u64,
    made: SystemTime,
    wanted: bool,
}

/// Marks a thumbnail as used now, unless it was within the hour, so that
/// trimming takes those least recently used first.
pub fn used(file: &Path) {
    let now = crate::clock::now();
    let stale = fs::metadata(file)
        .and_then(|meta| meta.modified())
        .is_ok_and(|made| now.duration_since(made).is_ok_and(|age| age > FRESH));
    if stale {
        drop(fs::File::options().write(true).open(file).and_then(|f| f.set_modified(now)));
    }
}

/// How much the cache in `cache` holds.
#[must_use]
pub fn usage(cache: &Path) -> Usage {
    usage_of(&cache.join(FOLDER))
}

/// How much the shelves of pictures in `folder` hold.
pub(crate) fn usage_of(folder: &Path) -> Usage {
    total(&kept(folder, &HashSet::new()))
}

/// Makes room for `more` thumbnails under `limit` bytes.
///
/// Those of photos not in `keep` go, oldest first, while the cache and the
/// room it needs are over the limit. Those in `keep` go, oldest first, only while the cache itself is over
/// the limit, and then down to nine tenths of it, so that the next few
/// made do not set it off again. Thumbnails made before photos were turned
/// into sRGB all go. What is left is returned.
pub fn trim<S: BuildHasher>(
    cache: &Path,
    limit: u64,
    more: usize,
    keep: &HashSet<ContentHash, S>,
) -> Usage {
    drop(fs::remove_dir_all(cache.join(BEFORE)));
    let mut files = kept(&cache.join(FOLDER), keep);
    files.sort_by_key(|file| (file.wanted, file.made));
    let mut usage = total(&files);
    let over = usage.bytes > limit;
    let needed = u64::try_from(more).unwrap_or(u64::MAX).saturating_mul(usage.typical());
    let (spare, wanted): (Vec<Kept>, Vec<Kept>) = files.into_iter().partition(|f| !f.wanted);
    remove(spare, &mut usage, limit.saturating_sub(needed));
    if over {
        remove(wanted, &mut usage, limit - limit / 10);
    }
    usage
}

/// Removes `files` in turn until the cache is down to `target` bytes.
fn remove(files: Vec<Kept>, usage: &mut Usage, target: u64) {
    for file in files {
        if usage.bytes <= target {
            return;
        }
        if fs::remove_file(&file.path).is_ok() {
            usage.bytes = usage.bytes.saturating_sub(file.bytes);
            usage.files = usage.files.saturating_sub(1);
        }
    }
}

/// Every file on the shelves in `folder`, noting those of photos in
/// `keep`. Large thumbnails are never noted: they make way for small ones,
/// which every photo should have.
fn kept<S: BuildHasher>(folder: &Path, keep: &HashSet<ContentHash, S>) -> Vec<Kept> {
    let Ok(folders) = fs::read_dir(folder) else { return Vec::new() };
    let files = folders.flatten().filter_map(|folder| fs::read_dir(folder.path()).ok());
    files
        .flatten()
        .flatten()
        .filter_map(|file| {
            let meta = file.metadata().ok().filter(fs::Metadata::is_file)?;
            let path = file.path();
            let content =
                path.file_stem().and_then(|stem| ContentHash::parse_hex(&stem.to_string_lossy()));
            Some(Kept {
                wanted: content.is_some_and(|content| keep.contains(&content)),
                bytes: meta.len(),
                made: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
            })
        })
        .collect()
}

fn total(files: &[Kept]) -> Usage {
    Usage { files: files.len(), bytes: files.iter().map(|file| file.bytes).sum() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::thumbnail_file;

    /// A thumbnail of `bytes` bytes for the photo numbered `at`, made
    /// `age` seconds before the newest.
    fn make(cache: &Path, at: u8, bytes: usize, age: u64) -> ContentHash {
        let content = ContentHash::from_bytes([at; 32]);
        let file = thumbnail_file(cache, content);
        fs::create_dir_all(file.parent().expect("folder")).expect("folder");
        fs::write(&file, vec![0; bytes]).expect("thumbnail");
        let made = crate::clock::now() - Duration::from_secs(age);
        fs::File::options()
            .write(true)
            .open(&file)
            .and_then(|f| f.set_modified(made))
            .expect("age");
        content
    }

    fn exists(cache: &Path, content: ContentHash) -> bool {
        thumbnail_file(cache, content).exists()
    }

    #[test]
    fn an_empty_or_missing_cache_holds_nothing() {
        let cache = tempfile::tempdir().expect("temp");
        assert_eq!(usage(cache.path()), Usage::default());
        assert_eq!(Usage::default().typical(), TYPICAL_BYTES);
        assert_eq!(Usage { files: 2, bytes: 100 }.room(250), 3);
        assert_eq!(Usage { files: 2, bytes: 300 }.room(250), 0);
    }

    #[test]
    fn photos_gone_from_the_library_make_room_first_oldest_first() {
        let cache = tempfile::tempdir().expect("temp");
        let ours = make(cache.path(), 1, 100, 300);
        let old = make(cache.path(), 2, 100, 200);
        let newer = make(cache.path(), 3, 100, 100);
        fs::write(cache.path().join(FOLDER).join("stray"), b"x").expect("a stray file");
        let before = cache.path().join(BEFORE).join("ab");
        fs::create_dir_all(&before).expect("old folder");
        fs::write(before.join("old.jpg"), b"in the old colours").expect("old thumbnail");
        let left = trim(cache.path(), 1000, 8, &HashSet::from([ours]));
        assert!(!cache.path().join(BEFORE).exists(), "the old thumbnails went");
        assert_eq!(left, Usage { files: 2, bytes: 200 });
        assert!(exists(cache.path(), ours) && !exists(cache.path(), old));
        assert!(exists(cache.path(), newer), "room was made with the oldest");
        assert_eq!(usage(cache.path()), left);
    }

    #[test]
    fn using_a_thumbnail_keeps_it_longer() {
        let cache = tempfile::tempdir().expect("temp");
        let old = make(cache.path(), 1, 100, 7200);
        let newer = make(cache.path(), 2, 100, 3600 + 60);
        let file = thumbnail_file(cache.path(), old);
        used(&file);
        let fresh = |content| {
            let made =
                fs::metadata(thumbnail_file(cache.path(), content)).and_then(|m| m.modified());
            made.expect("made").elapsed().is_ok_and(|age| age < Duration::from_mins(1))
        };
        assert!(fresh(old));
        let left = trim(cache.path(), 150, 0, &HashSet::from([old, newer]));
        assert_eq!(left.files, 1);
        assert!(file.exists(), "the one used lately stays");
        used(&cache.path().join("gone.jpg"));
    }

    #[test]
    fn files_of_the_library_go_only_when_over_the_limit() {
        let cache = tempfile::tempdir().expect("temp");
        let photos: Vec<_> =
            (0..10).map(|at| make(cache.path(), at, 100, u64::from(10 - at))).collect();
        let keep: HashSet<_> = photos.iter().copied().collect();
        assert_eq!(trim(cache.path(), 1000, 5, &keep).files, 10, "at the limit, all stay");
        let left = trim(cache.path(), 500, 0, &keep);
        assert_eq!(left, Usage { files: 4, bytes: 400 }, "down to nine tenths of the limit");
        assert!(!exists(cache.path(), photos[5]) && exists(cache.path(), photos[6]));
    }
}
