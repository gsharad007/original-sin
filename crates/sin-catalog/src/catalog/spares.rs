//! Letting go of the copies nothing is lost without.

use std::collections::HashMap;
use std::path::Path;

use super::Catalog;
use crate::held::Held;
use crate::meta::{Flag, Meta};

impl Catalog {
    /// Each photo that is a file's copy, or holds the same picture as a
    /// better one, with that one: the last first, so what is said of a copy
    /// of a copy goes all the way up. Those the user flagged, turned or
    /// edited apart are left, as is a photo whose raw file has no copy, and
    /// one if it or the better one is not `there`. If the better one was
    /// rejected, the best of its copies is kept in its place.
    #[must_use]
    pub fn spares(&self, there: impl Fn(&Path) -> bool) -> Vec<(usize, usize)> {
        let there = |at: usize| self.entries.get(at).is_some_and(|entry| there(entry.path()));
        let heirs = self.heirs(there);
        let spare = |at| self.spare_of(at, &heirs).filter(|&kept| there(at) && there(kept));
        let whole = |at: &usize| self.stacks().partners(*at).iter().all(|&at| spare(at).is_some());
        let all = self.copies().groups.iter().flat_map(|group| group.iter().rev().copied());
        all.filter(whole).filter_map(|at| Some((at, spare(at)?))).collect()
    }

    /// The best copy of each photo that is there and not rejected itself.
    fn heirs(&self, there: impl Fn(usize) -> bool) -> HashMap<usize, usize> {
        let ranked = self.copies().groups.iter().flatten().rev().copied();
        let left = ranked.filter(|&at| there(at) && !self.is_rejected(at));
        left.filter_map(|at| Some((self.better_than(at)?, at))).collect()
    }

    fn is_rejected(&self, at: usize) -> bool {
        self.entries.get(at).is_some_and(|entry| entry.meta.flag == Flag::Rejected)
    }

    /// The better photo that shows all the one at `at` does.
    fn better_than(&self, at: usize) -> Option<usize> {
        self.copies().kin.get(&at).filter(|(kin, _)| kin.is_spare()).map(|(_, better)| *better)
    }

    /// The photo to keep if the one at `at` is a spare copy: the better one
    /// or, if that was rejected, its heir.
    fn spare_of(&self, at: usize, heirs: &HashMap<usize, usize>) -> Option<usize> {
        let better = self.better_than(at)?;
        let heir = || heirs.get(&better).copied().filter(|&heir| heir != at);
        let kept = if self.is_rejected(better) { heir()? } else { better };
        let (copy, best) = (&self.entries.get(at)?.meta, &self.entries.get(kept)?.meta);
        let shown_alike = (&copy.develop, copy.rotation) == (&best.develop, best.rotation);
        (copy.flag == Flag::Unflagged && shown_alike).then_some(kept)
    }

    /// Rejects these spare copies, giving what was said of each, and its
    /// albums, to the better photo it is a copy of. Gives what was said
    /// before of each photo changed.
    pub fn reject_spares(&mut self, spares: Vec<(usize, usize)>) -> Vec<(usize, Held<Meta>)> {
        spares.into_iter().flat_map(|(spare, better)| self.reject(spare, better)).collect()
    }

    fn reject(&mut self, spare: usize, better: usize) -> Vec<(usize, Held<Meta>)> {
        let of = |at: usize| self.entries.get(at).cloned();
        let (Some(copy), Some(best)) = (of(spare), of(better)) else { return Vec::new() };
        self.join_albums(copy.path(), best.path());
        let rejected = Meta { flag: Flag::Rejected, ..Meta::clone(&copy.meta) };
        let mut before = vec![(spare, copy.meta.clone())];
        self.replace_meta(spare, rejected);
        let richer = best.meta.richer_by(&copy.meta);
        before.extend((best.meta != richer).then_some((better, best.meta)));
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
