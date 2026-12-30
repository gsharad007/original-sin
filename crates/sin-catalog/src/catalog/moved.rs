//! Photos whose files moved or were given another name.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{Catalog, Overview};
use crate::entry::Entry;
use crate::moves::Moves;
use crate::spread::picked;

/// A photo's path, and the one it moves to.
type Move = (PathBuf, PathBuf);

/// What came of moving photos.
#[derive(Debug, Default)]
pub struct Relocated {
    /// The moves made, as they were asked for.
    pub made: Vec<Move>,
    /// Those not made: the old path is unknown, or the new one taken.
    pub refused: Vec<Move>,
    /// The moves made, for whatever else names photos to follow.
    pub moves: Moves,
}

impl Catalog {
    /// Gives photos their new paths after moves or renames, in their albums,
    /// their virtual copies and the counts too. Each keeps its place, so
    /// positions held elsewhere stay right.
    pub fn relocate(&mut self, moves: Vec<Move>, overview: &mut Overview) -> Relocated {
        let places = self.at_paths(moves.iter().map(|(from, _)| from.as_path()));
        let places = Vec::from_iter(BTreeSet::from_iter(places));
        let before = self.entries_at(&places);
        let (made, refused): (Vec<Move>, Vec<Move>) =
            moves.into_iter().partition(|(from, to)| self.readdress(from, to).is_some());
        let mut moves = Moves::of(&made);
        self.albums.follow(&mut moves);
        self.settle(overview, (before, self.entries_at(&places)));
        Relocated { made, refused, moves }
    }

    fn entries_at(&self, places: &[usize]) -> Vec<Entry> {
        picked(places, |_, &at| self.entries.get(at).cloned())
    }

    /// Gives the photo and its virtual copies this path, if there is one at
    /// the old path and none at the new.
    fn readdress(&mut self, from: &Path, to: &Path) -> Option<()> {
        self.find(from).filter(|_| self.find(to).is_none())?;
        for at in self.paths.leave(from) {
            let entry = self.entries.get_mut(at)?;
            to.clone_into(&mut entry.facts.path);
            self.paths.note(entry, at);
        }
        Some(())
    }

    /// Finds and counts again what hangs on the paths of these photos.
    fn settle(&mut self, overview: &mut Overview, (before, now): (Vec<Entry>, Vec<Entry>)) {
        if before.iter().zip(&now).any(|(was, is)| was.is_trashed() != is.is_trashed()) {
            self.forget_found();
        }
        for photos in [&before, &now] {
            self.found.restack(folders(photos));
        }
        self.count_change(overview, (&before, &now));
        // WHY: letting go of many photos' details takes longer than a frame has
        rayon::spawn(move || drop((before, now)));
    }
}

/// The folders of these photos, each once for a run of photos in it.
fn folders(photos: &[Entry]) -> Vec<PathBuf> {
    let mut folders = picked(photos, |_, photo| Some(photo.folder()));
    folders.dedup_by_key(|folder| folder.as_os_str());
    folders.into_iter().map(Path::to_path_buf).collect()
}
