//! What the workers are to load, and what may be let go of.

use std::path::{Path, PathBuf};

use super::ahead::Ahead;
use super::{Job, QUEUE_LIMIT};
use crate::gallery::Key;

/// The pictures asked for, newest last, and the thumbnails to make ahead.
#[derive(Default)]
pub(super) struct Queue {
    pub(super) asked: Vec<Job>,
    /// Map tiles, which workers of their own fetch: a slow map holds up no
    /// photo.
    pub(super) tiles: Vec<Job>,
    /// Pieces of a photo at its own size, which a worker of their own makes.
    pub(super) parts: Vec<Job>,
    pub(super) ahead: Ahead,
    /// The photos the workers are drawing now.
    busy: Vec<(usize, PathBuf)>,
}

impl Queue {
    /// Queues these pictures, and gives what that drops: older wishes for
    /// the same photos, and the oldest of too many.
    pub(super) fn ask(&mut self, fresh: Vec<Key>, root: Option<&Path>) -> Vec<Job> {
        let superseded = |job: &mut Job| is_superseded(&job.key, &fresh);
        let mut dropped: Vec<Job> = self.asked.extract_if(.., superseded).collect();
        // WHY: the newest is made first, and a small thumbnail is there sooner
        let (large, others): (Vec<_>, Vec<_>) = fresh.into_iter().partition(Key::is_large_thumb);
        for key in large.into_iter().chain(others) {
            let line = self.line_for(&key);
            dropped.extend(add(line, Job { key, root: root.map(Path::to_path_buf) }));
        }
        dropped
    }

    /// Drops the wishes that are of use on screen only, and are no longer
    /// among those `wanted`: a photo stepped past, a piece zoomed away from.
    pub(super) fn keep(&mut self, wanted: &[Key]) -> Vec<Job> {
        let passed = |job: &mut Job| {
            matches!(job.key, Key::Full(..) | Key::Part(..)) && !wanted.contains(&job.key)
        };
        let photos = self.asked.extract_if(.., passed);
        photos.chain(self.parts.extract_if(.., passed)).collect()
    }

    const fn line_for(&mut self, key: &Key) -> &mut Vec<Job> {
        match key {
            Key::Tile(_) => &mut self.tiles,
            Key::Part(..) => &mut self.parts,
            Key::Thumb(..) | Key::Full(..) => &mut self.asked,
        }
    }

    /// The newest picture asked for of a photo no worker is drawing: two at
    /// once would slow each other, and could arrive in the wrong order.
    pub(super) fn take(&mut self) -> Option<Job> {
        let is_free = |job: &Job| job.key.place().is_none_or(|place| !self.is_busy(place));
        let job = self.asked.remove(self.asked.iter().rposition(is_free)?);
        self.busy.extend(job.key.place().map(|(kind, path)| (kind, path.to_path_buf())));
        Some(job)
    }

    /// Notes that a worker is done with this picture.
    pub(super) fn done(&mut self, key: &Key) {
        let place = key.place();
        self.busy.retain(|(kind, path)| Some((*kind, path.as_path())) != place);
    }

    fn is_busy(&self, (kind, path): (usize, &Path)) -> bool {
        self.busy.iter().any(|(k, p)| *k == kind && p == path)
    }
}

/// Whether another picture of the same photo is wanted instead.
fn is_superseded(asked: &Key, fresh: &[Key]) -> bool {
    let place = asked.place();
    place.is_some() && fresh.iter().any(|key| key.place() == place && key != asked)
}

/// Queues one more, and gives the oldest where that is one too many.
fn add(asked: &mut Vec<Job>, more: Job) -> Option<Job> {
    asked.push(more);
    (asked.len() > QUEUE_LIMIT).then(|| asked.remove(0))
}
