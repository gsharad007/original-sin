use foldhash::{HashMap, HashMapExt as _, HashSet};
use sin_core::ContentHash;

use super::Catalog;
use super::copies::Photo;
use crate::duplicates;
use crate::entry::Entry;
use crate::highlights;
use crate::quality;

impl Catalog {
    /// Notes which photos, each taken soon after another, a model finds
    /// near-duplicates of each other, such as a scene shot again; they are
    /// then among the copies and look-alikes. `point` gives what the model
    /// made of a photo, if it has looked at it, and `alike` compares two.
    /// Videos, virtual copies and files stacked together are not compared.
    pub fn liken<P: Sync>(
        &mut self,
        point: impl Fn(ContentHash) -> Option<P>,
        alike: impl Fn(&P, &P) -> bool + Sync,
    ) {
        let looked: Vec<(i64, usize, P)> = self.looked(point).collect();
        let times = looked.iter().enumerate().map(|(local, (taken, ..))| (*taken, local));
        let stacks = self.stacks();
        let cover = |at: usize| stacks.cover_of(at).unwrap_or(at);
        let content = |local: usize| {
            let (_, at, _) = looked.get(local)?;
            self.entries.get(*at).map(|entry| entry.facts.content)
        };
        let likened = duplicates::nearby(times.collect(), |one, other| {
            let differ = content(one) != content(other);
            let pair = looked.get(one).zip(looked.get(other)).filter(|_| differ);
            let likes = |a: &P, b: &P| alike(a, b);
            pair.is_some_and(|((_, a, x), (_, b, y))| cover(*a) != cover(*b) && likes(x, y))
        });
        let contents = |(one, other)| Some((content(one)?, content(other)?));
        let likened = likened.into_iter().filter_map(contents).collect();
        self.now_likened(likened);
    }

    /// Keeps the copies found while no photo is or was a near-duplicate.
    fn now_likened(&mut self, likened: Vec<(ContentHash, ContentHash)>) {
        if !likened.is_empty() || self.likened.as_ref().is_some_and(|before| !before.is_empty()) {
            self.found.copies.take();
        }
        self.likened = Some(likened);
    }

    /// When each dated photo was taken, where it is, and what `point` gives
    /// for it, leaving out those it gives nothing for.
    fn looked<P>(
        &self,
        point: impl Fn(ContentHash) -> Option<P>,
    ) -> impl Iterator<Item = (i64, usize, P)> {
        let entries = self.entries.iter().enumerate();
        entries.filter(|(_, e)| !e.is_copy() && !e.is_video()).filter_map(move |(at, entry)| {
            let taken = entry.taken()?;
            Some((taken, at, point(entry.facts.content)?))
        })
    }

    /// Whether [`Self::liken`] has been asked since the catalog was made
    /// or [`Self::forget_likeness`] last called.
    pub const fn is_likened(&self) -> bool {
        self.likened.is_some()
    }

    /// Drops what [`Self::liken`] found, as when the model has looked at
    /// more photos.
    pub fn forget_likeness(&mut self) {
        self.likened = None;
        self.found.copies.take();
    }

    /// The photos [`Self::liken`] found near-duplicates, both ways round.
    pub(super) fn likened_pairs(&self) -> HashSet<(ContentHash, ContentHash)> {
        self.likened.iter().flatten().flat_map(|&(a, b)| [(a, b), (b, a)]).collect()
    }

    /// The groups [`Self::liken`] found among these, by position.
    pub(super) fn likened_groups(&self, photos: &[Photo<'_>]) -> Vec<Vec<usize>> {
        let Some(likened) = self.likened.as_ref().filter(|pairs| !pairs.is_empty()) else {
            return Vec::new();
        };
        let mut first: HashMap<ContentHash, usize> = HashMap::new();
        for (at, entry) in photos {
            first.entry(entry.facts.content).or_insert(*at);
        }
        let pairs = likened.iter().filter_map(|(a, b)| Some((*first.get(a)?, *first.get(b)?)));
        duplicates::paired(self.entries.len(), pairs)
    }

    /// The best and most varied of `chosen`, in its order, one of each
    /// burst or set of look-alikes: see [`highlights::pick`].
    pub fn highlights(&self, chosen: &[usize]) -> Vec<usize> {
        highlights::pick(&self.entries, chosen, &self.alike_among(chosen))
    }

    /// Sets of photos among `chosen` of which one will do: copies of one
    /// file, and photos taken within a quarter of an hour of each other
    /// that look alike, that the description model found near-duplicates,
    /// or that one camera took in a burst. Comparing only photos taken
    /// near each other keeps this quick for a whole library.
    pub(super) fn alike_among(&self, chosen: &[usize]) -> Vec<Vec<usize>> {
        let photos: Vec<(usize, &Entry)> = (chosen.iter())
            .filter_map(|&at| Some((at, self.entries.get(at)?)))
            .filter(|(_, entry)| !entry.is_copy())
            .collect();
        let mut pairs = self.taken_alike(&photos);
        let contents: Vec<(usize, ContentHash)> = photos
            .iter()
            .enumerate()
            .map(|(local, (_, entry))| (local, entry.facts.content))
            .collect();
        let copies = duplicates::identical(&contents);
        pairs.extend(duplicates::linked(&copies));
        let sets = duplicates::paired(photos.len(), pairs);
        let chosen = |local: usize| photos.get(local).map(|&(at, _)| at);
        sets.into_iter().map(|set| set.into_iter().filter_map(chosen).collect()).collect()
    }

    /// Pairs of `photos`, by their place in it, taken within a quarter of
    /// an hour of each other that look alike, were found near-duplicates,
    /// or were taken by one camera in a burst.
    fn taken_alike(&self, photos: &[(usize, &Entry)]) -> Vec<(usize, usize)> {
        let times =
            photos.iter().enumerate().filter_map(|(local, (_, e))| Some((e.taken()?, local)));
        let likened = self.likened_pairs();
        let same = |a: usize, b: usize| {
            let (Some(&(_, one)), Some(&(_, other))) = (photos.get(a), photos.get(b)) else {
                return false;
            };
            let looks =
                one.facts.visual.zip(other.facts.visual).is_some_and(|(x, y)| x.looks_like(y));
            let burst = one.camera().is_some()
                && one.camera() == other.camera()
                && one
                    .taken()
                    .zip(other.taken())
                    .is_some_and(|(x, y)| (x - y).abs() <= quality::BURST_GAP);
            let again = || likened.contains(&(one.facts.content, other.facts.content));
            looks || burst || (!likened.is_empty() && again())
        };
        duplicates::nearby(times.collect(), same)
    }
}
