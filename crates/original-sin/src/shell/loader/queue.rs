//! What the workers are to load, and what may be let go of.

use std::path::Path;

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
    pub(super) ahead: Ahead,
}

impl Queue {
    /// Queues these pictures, and gives what that drops: older wishes for
    /// the same photos, and the oldest of too many.
    pub(super) fn ask(&mut self, fresh: Vec<Key>, root: Option<&Path>) -> Vec<Job> {
        let superseded = |job: &mut Job| is_superseded(&job.key, &fresh);
        let mut dropped: Vec<Job> = self.asked.extract_if(.., superseded).collect();
        let jobs = fresh.into_iter().map(|key| Job { key, root: root.map(Path::to_path_buf) });
        let (tiles, photos): (Vec<Job>, Vec<Job>) =
            jobs.partition(|job| matches!(job.key, Key::Tile(_)));
        dropped.extend(add(&mut self.asked, photos));
        dropped.extend(add(&mut self.tiles, tiles));
        dropped
    }
}

/// Whether another picture of the same photo is wanted instead.
fn is_superseded(asked: &Key, fresh: &[Key]) -> bool {
    let photo = asked.photo();
    photo.is_some() && fresh.iter().any(|key| key.photo() == photo && key != asked)
}

/// Queues more, and gives the oldest where that is too many.
fn add(asked: &mut Vec<Job>, more: Vec<Job>) -> Vec<Job> {
    asked.extend(more);
    asked.drain(..asked.len().saturating_sub(QUEUE_LIMIT)).collect()
}
