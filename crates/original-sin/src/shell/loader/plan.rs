//! What of a library's pictures is still to be made ahead: what the cache
//! lacks, as much as fits in it.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use sin_core::ContentHash;
use sin_imaging::{picture, previews, thumbs};

use super::Shared;
use super::ahead::{Tell, Told, Wanted};
use crate::app::library::Making;

/// Lists what is to be made ahead for the workers, telling what the cache
/// holds and how much there is to do.
pub(super) fn begin_ahead(
    shared: &Shared,
    (round, cache): (u64, &Path),
    (making, tell): (&Making, &Tell),
) {
    let (missing, usage) = plan(cache, making);
    let large = making.large.then(|| Told::Large(previews::usage(cache)));
    std::iter::once(Told::Usage(usage)).chain(large).for_each(|told| tell(told));
    let total = missing.len();
    let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
    // WHY: told while the list is held, so no count can overtake it
    if queue.ahead.fill(round, making.root.clone().into(), missing, Arc::clone(tell)) {
        tell(Told::Progress(0, total));
    }
}

/// The photos whose thumbnails the cache lacks, as many as fit under the
/// limit once it is trimmed to make room, then those whose screen-size
/// copies it lacks; and what it holds before any is made.
pub(super) fn plan(cache: &Path, making: &Making) -> (VecDeque<Wanted>, thumbs::Usage) {
    let keep: HashSet<_> = making.photos.iter().map(|photo| photo.content).collect();
    let thumbnail = |content| picture::thumbnail_file(cache, content);
    let mut missing: VecDeque<_> = lacking(making, thumbnail).map(|(p, c)| (p, c, false)).collect();
    let usage = thumbs::trim(cache, making.limit, missing.len(), &keep);
    missing.truncate(usage.room(making.limit));
    missing.extend(plan_large(cache, making));
    (missing, usage)
}

/// The photos in added folders whose screen-size copies the cache lacks;
/// if none are wanted, those there go.
fn plan_large(cache: &Path, making: &Making) -> Vec<Wanted> {
    if !making.large {
        // WHY: what cannot be removed now is removed the next time
        drop(previews::clear(cache));
        return Vec::new();
    }
    let added = lacking(making, |content| previews::file(cache, content));
    added.filter(|(path, _)| path.is_absolute()).map(|(p, c)| (p, c, true)).collect()
}

/// The photos without this file in the cache whose own can be read now.
fn lacking(
    making: &Making,
    file: impl Fn(ContentHash) -> PathBuf,
) -> impl Iterator<Item = (PathBuf, ContentHash)> {
    let without = making.photos.iter().filter(move |photo| !file(photo.content).exists());
    let there = without.filter(|photo| photo.path.is_relative() || photo.path.exists());
    there.map(|photo| (photo.path.clone(), photo.content))
}
