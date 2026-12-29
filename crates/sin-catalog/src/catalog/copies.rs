//! Which photos are copies of each other, or look alike.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use sin_core::ContentHash;

use super::Catalog;
use crate::copies::{Copies, Judge, Kin, has_picture_hash, shutter};
use crate::duplicates;
use crate::entry::Entry;
use crate::likeness::Likeness;

/// Sets of photos that belong together, by place.
type Sets = Vec<Vec<usize>>;

impl Catalog {
    pub(super) fn find_copies(&self) -> Copies {
        let groups = duplicates::paired(self.entries.len(), duplicates::linked(&self.alike_sets()));
        self.judging().sorted(groups)
    }

    fn judging(&self) -> Judge<'_> {
        Judge {
            entries: &self.entries,
            stacks: self.stacks(),
            pictures: &self.pictures,
            likened: self.likened_pairs(),
            likeness: self.likeness,
        }
    }

    /// Finds the best of each group of copies again, by what was said of
    /// the photos since; which photos are copies stays as it is.
    pub fn rank_copies(&mut self) {
        if let Some(copies) = self.found.copies.take() {
            self.found.copies = self.judging().sorted(copies.groups).into();
        }
    }

    fn alike_sets(&self) -> Sets {
        let looks = self.likeness.distance().map(|distance| self.look_alikes(distance));
        let scenes = self.likeness.takes_scenes().then(|| self.likened_groups());
        [Some(self.same_pictures()), looks, scenes].into_iter().flatten().flatten().collect()
    }

    /// Each photo's place, but for virtual copies and what a phone threw
    /// away.
    fn photos(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.entries.iter().enumerate().filter(|(_, entry)| !entry.is_copy() && !entry.is_trashed())
    }

    /// Files with the same bytes, and those known to hold one picture.
    fn same_pictures(&self) -> Sets {
        let contents: Vec<_> = self.photos().map(|(at, e)| (at, e.facts.content)).collect();
        let picture = |(at, e): (usize, &Entry)| Some((at, *self.pictures.get(&e.facts.content)?));
        let pictures: Vec<_> = self.photos().filter_map(picture).collect();
        [duplicates::identical(&contents), duplicates::identical(&pictures)].concat()
    }

    /// Photos that look alike, and those of one press of the shutter. The
    /// raw file or video kept with a photo is none of its copies.
    fn look_alikes(&self, distance: u32) -> Sets {
        let stacks = self.stacks();
        let photos = || self.photos().filter(|(at, _)| stacks.cover_of(*at).is_none());
        let looks: Vec<_> = photos().filter_map(|(at, e)| Some((at, e.facts.visual?))).collect();
        let pressed = photos().filter_map(|(at, e)| Some((at, shutter(&e.facts)?)));
        let pressed: Vec<_> = pressed.collect();
        [duplicates::alike(distance, &looks), duplicates::identical(&pressed)].concat()
    }

    /// Every photo that has a near-duplicate.
    pub fn duplicates(&self) -> BTreeSet<usize> {
        self.copies().groups.iter().flatten().copied().collect()
    }

    /// How alike photos must be to be among the copies.
    pub fn set_likeness(&mut self, likeness: Likeness) {
        if self.likeness != likeness {
            self.likeness = likeness;
            self.forget_likeness();
        }
    }

    /// Notes the hashes of photos' pictures, by their content, which tell
    /// copies with other details from photos that only look alike.
    pub fn learn_pictures(&mut self, found: impl IntoIterator<Item = (ContentHash, ContentHash)>) {
        self.pictures.extend(found);
        self.found.copies.take();
    }

    /// The photos that may be copies with other details, whose pictures'
    /// hashes are still to be learned.
    #[must_use]
    pub fn unsure_pictures(&self) -> Vec<(PathBuf, ContentHash)> {
        let pairs = self.copies().kin.iter().filter_map(|(&at, &kin)| self.unsure(at, kin));
        let unknown = |entry: &&Entry| {
            has_picture_hash(entry.path()) && !self.pictures.contains_key(&entry.facts.content)
        };
        let asked = pairs.flatten().filter(unknown);
        let asked = asked.map(|entry| (entry.path().to_path_buf(), entry.facts.content));
        asked.collect::<BTreeMap<_, _>>().into_iter().collect()
    }

    /// A photo and the better one it was compared with, if they look the
    /// same and may hold one picture.
    fn unsure(&self, at: usize, (kin, better): (Kin, usize)) -> Option<[&Entry; 2]> {
        let (one, other) = (self.entries.get(better)?, self.entries.get(at)?);
        let look = |entry: &Entry| entry.facts.shape.zip(entry.facts.visual);
        let same = look(one).is_some() && look(one) == look(other);
        let open = matches!(kin, Kin::Resaved | Kin::Alike | Kin::Again);
        (open && same).then_some([one, other])
    }
}
