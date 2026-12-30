//! Which photos are copies of each other, or look alike.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use sin_core::ContentHash;

use super::Catalog;
use crate::copies::{Copies, Judge, Kin, has_picture_hash, shutter};
use crate::duplicates;
use crate::entry::Entry;
use crate::likeness::Likeness;
use crate::spread::picked;

/// Sets of photos that belong together, by place.
type Sets = Vec<Vec<usize>>;

/// A photo and its place.
pub(super) type Photo<'a> = (usize, &'a Entry);

impl Catalog {
    pub(super) fn find_copies(&self) -> Copies {
        self.copies_among(&(0..self.len()).collect::<Vec<_>>())
    }

    /// The copies and look-alikes among the photos at these places.
    fn copies_among(&self, among: &[usize]) -> Copies {
        let sets = self.alike_sets(&self.photos(among));
        self.judging().sorted(duplicates::paired(self.len(), duplicates::linked(&sets)))
    }

    /// The copies as `moved` says where each photo is now, looking again
    /// only at the groups that photos have left.
    pub(super) fn moved_copies(
        &self,
        copies: Copies,
        moved: impl Fn(usize) -> Option<usize>,
    ) -> Copies {
        let (whole, broken) = copies.moved(moved);
        whole.with(self.copies_among(&broken.concat()))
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

    fn alike_sets(&self, photos: &[Photo<'_>]) -> Sets {
        let looks = || self.likeness.distance().map(|distance| self.look_alikes(photos, distance));
        let scenes = || self.likeness.takes_scenes().then(|| self.likened_groups(photos));
        let others = || rayon::join(looks, scenes);
        let (same, (looks, scenes)) = rayon::join(|| self.same_pictures(photos), others);
        [Some(same), looks, scenes].into_iter().flatten().flatten().collect()
    }

    /// The photos at these places, but for virtual copies and what a phone
    /// threw away.
    fn photos(&self, among: &[usize]) -> Vec<Photo<'_>> {
        let is_photo = |entry: &Entry| !entry.is_copy() && !entry.is_trashed();
        picked(among, |_, &at| Some((at, self.entries.get(at).filter(|entry| is_photo(entry))?)))
    }

    /// Files with the same bytes, and those known to hold one picture.
    fn same_pictures(&self, photos: &[Photo<'_>]) -> Sets {
        let contents = picked(photos, |_, (at, e)| Some((*at, e.facts.content)));
        let picture = |(at, e): &Photo<'_>| Some((*at, *self.pictures.get(&e.facts.content)?));
        let pictures: Vec<_> = photos.iter().filter_map(picture).collect();
        let pictures = || duplicates::identical(&pictures);
        let (mut same, held) = rayon::join(|| duplicates::identical(&contents), pictures);
        same.extend(held);
        same
    }

    /// Photos that look alike, and those of one press of the shutter. The
    /// raw file or video kept with a photo is none of its copies.
    fn look_alikes(&self, photos: &[Photo<'_>], distance: u32) -> Sets {
        let stacks = self.stacks();
        let own = photos.iter().copied().filter(|(at, _)| stacks.cover_of(*at).is_none());
        let own: Vec<Photo<'_>> = own.collect();
        let looks = picked(&own, |_, (at, e)| Some((*at, e.facts.visual?)));
        let pressed =
            || duplicates::identical(&picked(&own, |_, &(at, e)| Some((at, shutter(&e.facts)?))));
        let (mut alike, pressed) = rayon::join(|| duplicates::alike(distance, &looks), pressed);
        alike.extend(pressed);
        alike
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
