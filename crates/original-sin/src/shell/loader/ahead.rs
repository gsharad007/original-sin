//! Thumbnails made ahead of being asked for: a list in the order they are
//! wanted, handed to a few workers at a time and counted, so the progress
//! can be shown.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sin_core::ContentHash;

/// A photo whose thumbnail to make ahead.
pub(super) struct Photo {
    pub(super) round: u64,
    pub(super) root: Arc<Path>,
    pub(super) path: PathBuf,
    pub(super) content: ContentHash,
}

#[derive(Default)]
pub(super) struct Ahead {
    /// Counts the lists, so a photo of a list since replaced is not counted.
    round: u64,
    root: Option<Arc<Path>>,
    photos: VecDeque<(PathBuf, ContentHash)>,
    /// Workers making a thumbnail ahead now, from whichever list.
    busy: usize,
    done: usize,
    total: usize,
}

impl Ahead {
    /// Drops the list, and any still being found, for a newer one.
    pub(super) fn restart(&mut self) {
        self.round += 1;
        self.root = None;
        self.photos.clear();
        (self.done, self.total) = (0, 0);
    }

    /// The list now wanted.
    pub(super) const fn round(&self) -> u64 {
        self.round
    }

    /// The photos of `round` to make, unless a newer list replaced it.
    pub(super) fn fill(
        &mut self,
        round: u64,
        root: Arc<Path>,
        photos: VecDeque<(PathBuf, ContentHash)>,
    ) {
        if round == self.round {
            self.total = photos.len();
            self.root = Some(root);
            self.photos = photos;
        }
    }

    /// The next photo, unless `limit` workers are busy with others.
    pub(super) fn take(&mut self, limit: usize) -> Option<Photo> {
        if self.busy >= limit {
            return None;
        }
        let root = Arc::clone(self.root.as_ref()?);
        let (path, content) = self.photos.pop_front()?;
        self.busy += 1;
        Some(Photo { round: self.round, root, path, content })
    }

    /// Counts a photo made; true when the progress shown has moved.
    pub(super) const fn finish(&mut self, round: u64) -> bool {
        self.busy = self.busy.saturating_sub(1);
        if round != self.round {
            return false;
        }
        let before = self.percent();
        self.done += 1;
        self.percent() != before || self.done == self.total
    }

    /// How many are made, of how many, while some are left.
    pub(super) const fn progress(&self) -> Option<(usize, usize)> {
        if self.done < self.total { Some((self.done, self.total)) } else { None }
    }

    const fn percent(&self) -> usize {
        self.done * 100 / if self.total == 0 { 1 } else { self.total }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos(count: u8) -> VecDeque<(PathBuf, ContentHash)> {
        (0..count)
            .map(|at| (format!("{at}.jpg").into(), ContentHash::from_bytes([at; 32])))
            .collect()
    }

    #[test]
    fn photos_go_out_in_order_to_a_few_workers_at_a_time() {
        let mut ahead = Ahead::default();
        assert!(ahead.take(2).is_none(), "nothing to make yet");
        ahead.restart();
        let round = ahead.round();
        ahead.fill(round, Path::new("/lib").into(), photos(3));
        let first = ahead.take(2).expect("first");
        assert_eq!(first.path, Path::new("0.jpg"));
        assert!(ahead.take(2).is_some());
        assert!(ahead.take(2).is_none(), "two are busy");
        assert!(ahead.finish(first.round));
        assert_eq!(ahead.progress(), Some((1, 3)));
        assert_eq!(ahead.take(2).expect("third").path, Path::new("2.jpg"));
        assert!(ahead.finish(round) && ahead.finish(round));
        assert_eq!(ahead.progress(), None, "all made");
    }

    #[test]
    fn a_newer_list_replaces_the_older_one() {
        let mut ahead = Ahead::default();
        ahead.restart();
        let old = ahead.round();
        ahead.fill(old, Path::new("/lib").into(), photos(200));
        let busy = ahead.take(1).expect("busy");
        ahead.restart();
        let new = ahead.round();
        ahead.fill(old, Path::new("/lib").into(), photos(5));
        assert_eq!(ahead.progress(), None, "the older list came too late");
        ahead.fill(new, Path::new("/other").into(), photos(200));
        assert!(ahead.take(1).is_none(), "the older photo still takes a worker");
        assert!(!ahead.finish(busy.round), "and is not counted");
        let photo = ahead.take(1).expect("new");
        assert_eq!(&*photo.root, Path::new("/other"));
        assert!(!ahead.finish(photo.round), "under one percent is not worth a redraw");
    }
}
