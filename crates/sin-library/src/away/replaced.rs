//! Photos whose names others have taken while their disk was away, as when
//! a camera starts counting anew: what was said of them is not said of
//! those.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sin_core::Facts;
use sin_engine::held_now;

use super::photos;

/// Which of these photos in the folders are not those last read there, but
/// others.
pub(super) fn replaced<'a>(
    paths: impl Iterator<Item = &'a PathBuf>,
    (folders, scans): (&[PathBuf], Option<&Path>),
) -> HashSet<PathBuf> {
    let paths: Vec<&PathBuf> = paths.collect();
    let within = folders.iter().zip(scans.into_iter().cycle());
    let within = within.filter(|(folder, _)| paths.iter().any(|path| path.starts_with(folder)));
    within.flat_map(|(folder, scans)| in_folder(&paths, folder, scans)).collect()
}

fn in_folder(paths: &[&PathBuf], folder: &Path, scans: &Path) -> Vec<PathBuf> {
    let within = paths.iter().filter_map(|path| path.strip_prefix(folder).ok());
    let within: HashSet<PathBuf> = within.map(Path::to_path_buf).collect();
    let before = last_read(folder, scans);
    let now = held_now(folder, scans, &within.into_iter().collect::<Vec<_>>());
    let others =
        now.into_iter().filter(|now| before.get(&now.path).is_some_and(|b| !is_same(b, now)));
    others.map(|now| folder.join(now.path)).collect()
}

fn last_read(folder: &Path, scans: &Path) -> HashMap<PathBuf, Facts> {
    photos(folder, Some(scans)).into_iter().map(|facts| (facts.path.clone(), facts)).collect()
}

/// Whether both are one photo: the same bytes, or the same shot changed
/// by another program.
fn is_same(before: &Facts, now: &Facts) -> bool {
    let shot = |facts: &Facts| (facts.camera.clone(), facts.local, facts.fraction);
    before.content == now.content || (before.local.is_some() && shot(before) == shot(now))
}
