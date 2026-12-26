//! Where each file of a backup belongs.

use std::path::{Path, PathBuf};

use super::Way;
use crate::{check_places, library_files, place_of};

/// The library's folder, and those added to it that are there.
pub(super) struct Homes<'a> {
    library: &'a Path,
    /// Each added folder, after its place in the backup.
    others: Vec<(PathBuf, PathBuf)>,
    /// Those not there that the backup holds files of.
    pub(super) away: Vec<PathBuf>,
}

impl<'a> Homes<'a> {
    pub(super) fn of(way: Way<'a>) -> Result<Self, String> {
        check_places(way.library, way.backup)?;
        let backed_up = way.others.iter().filter(|other| place_of(way.backup, other).is_dir());
        let (there, away): (Vec<_>, Vec<_>) = backed_up.cloned().partition(|other| other.is_dir());
        for other in &there {
            check_places(other, way.backup)?;
        }
        let placed = there.into_iter().map(|other| (place_of(Path::new(""), &other), other));
        Ok(Self { library: way.library, others: placed.collect(), away })
    }

    /// In the added folder it came from while that is there, or else in
    /// the library, at the same place as in the backup.
    pub(super) fn of_file(&self, file: &Path) -> PathBuf {
        let added = self.others.iter().find_map(|(place, folder)| {
            file.strip_prefix(place).ok().map(|inside| folder.join(inside))
        });
        added.unwrap_or_else(|| self.library.join(file))
    }
}

/// The files the library holds for folders that are not there, as brought
/// back now or before: each with its full path in its own folder, and its
/// place in the library.
#[must_use]
pub fn housed(way: Way<'_>) -> Vec<(PathBuf, PathBuf)> {
    let away = way.others.iter().filter(|other| !other.is_dir());
    let files = away.flat_map(|other| {
        let place = place_of(Path::new(""), other);
        let (files, _) = library_files(&way.library.join(&place));
        files.into_iter().map(move |file| (other.join(&file), place.join(file)))
    });
    files.collect()
}
