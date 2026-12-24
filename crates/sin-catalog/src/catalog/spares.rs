//! Letting go of the copies nothing is lost without.

use std::path::Path;

use super::Catalog;
use crate::meta::{Flag, Meta};

impl Catalog {
    /// Each photo that is a file's copy, or holds the same picture as a
    /// better one, with that one: the last first, so what is said of a copy
    /// of a copy goes all the way up. Those the user flagged, turned or
    /// edited apart are left, as is a photo whose raw file has no copy, and
    /// one if it or the better one is not `there`.
    #[must_use]
    pub fn spares(&self, there: impl Fn(&Path) -> bool) -> Vec<(usize, usize)> {
        let there = |at: usize| self.entries.get(at).is_some_and(|entry| there(entry.path()));
        let spare = |at: usize| self.spare_of(at).filter(|&better| there(at) && there(better));
        let whole = |at: &usize| self.stacks().partners(*at).iter().all(|&at| spare(at).is_some());
        let all = self.copies().groups.iter().flat_map(|group| group.iter().rev().copied());
        all.filter(whole).filter_map(|at| Some((at, spare(at)?))).collect()
    }

    /// The better photo the one at `at` is a spare copy of.
    fn spare_of(&self, at: usize) -> Option<usize> {
        let (kin, better) = *self.copies().kin.get(&at)?;
        let (copy, best) = (&self.entries.get(at)?.meta, &self.entries.get(better)?.meta);
        let shown_alike = (&copy.develop, copy.rotation) == (&best.develop, best.rotation);
        let free = copy.flag == Flag::Unflagged && shown_alike;
        (kin.is_spare() && free).then_some(better)
    }

    /// Rejects these spare copies, giving what was said of each, and its
    /// albums, to the better photo it is a copy of. Gives what was said
    /// before of each photo changed.
    pub fn reject_spares(&mut self, spares: Vec<(usize, usize)>) -> Vec<(usize, Meta)> {
        spares.into_iter().flat_map(|(spare, better)| self.reject(spare, better)).collect()
    }

    fn reject(&mut self, spare: usize, better: usize) -> Vec<(usize, Meta)> {
        let of = |at: usize| self.entries.get(at).cloned();
        let (Some(copy), Some(best)) = (of(spare), of(better)) else { return Vec::new() };
        self.join_albums(copy.path(), best.path());
        let rejected = Meta { flag: Flag::Rejected, ..copy.meta.clone() };
        let mut before = vec![(spare, copy.meta.clone())];
        self.replace_meta(spare, rejected);
        let richer = best.meta.richer_by(&copy.meta);
        before.extend((richer != best.meta).then_some((better, best.meta)));
        self.replace_meta(better, richer);
        before
    }

    /// Puts the photo at `better` in every album `copy` is in.
    fn join_albums(&mut self, copy: &Path, better: &Path) {
        let albums: Vec<String> = self.albums.albums_of(copy).into_iter().map(Into::into).collect();
        for album in albums {
            self.albums.add(&album, [better]);
        }
    }
}
