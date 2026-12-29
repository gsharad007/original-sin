//! What a photo is to a better one, and which of a group is the best.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use sin_core::{ContentHash, Dimensions, Facts};

use super::{Copies, Kin};
use crate::entry::Entry;
use crate::likeness::Likeness;
use crate::meta::Flag;
use crate::quality::Quality;
use crate::stacks::Stacks;

/// How many of the better photos each is compared with, at most.
const COMPARED: usize = 100;

/// A photo of a group, what it is to a better one, and which one.
type Told = (usize, (Kin, usize));

/// What tells how two photos are kin.
pub(crate) struct Judge<'a> {
    pub entries: &'a [Entry],
    pub stacks: &'a Stacks,
    /// The hashes of the pictures of photos compared before.
    pub pictures: &'a HashMap<ContentHash, ContentHash>,
    /// Photos a model found near-duplicates, both ways round.
    pub likened: HashSet<(ContentHash, ContentHash)>,
    pub likeness: Likeness,
}

impl Judge<'_> {
    /// The groups put in order, the surest copies first, with what each
    /// photo in them is.
    pub(crate) fn sorted(&self, mut groups: Vec<Vec<usize>>) -> Copies {
        for group in &mut groups {
            group.sort_by_cached_key(|&at| Reverse(self.rank(at)));
        }
        let kin = groups.iter().flat_map(|group| self.within(group)).collect();
        let copies = Copies { groups: Vec::new(), kin };
        groups.sort_by_key(|group| (copies.least(group), group.iter().min().copied()));
        Copies { groups, ..copies }
    }

    /// What makes a photo the one to keep: what the user said of it, the
    /// best picture, what is kept with it.
    fn rank(&self, at: usize) -> Option<impl Ord + use<>> {
        let entry = self.entries.get(at)?;
        let flag = [Flag::Rejected, Flag::Unflagged, Flag::Picked];
        let flag = flag.into_iter().position(|flag| flag == entry.meta.flag);
        let said = entry.meta.tags.len() + entry.meta.people.len();
        let kept = (self.stacks.partners(at).len(), entry.meta.rating, said);
        let place = (entry.path().is_relative(), Reverse(entry.path().to_path_buf()));
        Some((flag, picture(entry), kept, place))
    }

    /// What each photo of a group but the first is to a better one.
    fn within(&self, group: &[usize]) -> Vec<Told> {
        let first = group.first().copied().unwrap_or_default();
        let compared = group.iter().enumerate().skip(1).map(|(place, &at)| {
            let better = group.iter().take(place.min(COMPARED));
            let kin = better.filter_map(|&better| Some((self.kin(better, at)?, better)));
            (at, kin.min_by_key(|(kin, _)| *kin).unwrap_or((Kin::Alike, first)))
        });
        compared.collect()
    }

    /// What the second photo is to the first, if anything.
    fn kin(&self, better: usize, other: usize) -> Option<Kin> {
        let (a, b) = (&self.entries.get(better)?.facts, &self.entries.get(other)?.facts);
        let alike = self.looks_alike(a, b);
        let again = self.likened.contains(&(a.content, b.content));
        let looks = alike.then_some(Kin::Alike).or_else(|| again.then_some(Kin::Again));
        self.same_file(a, b).or_else(|| same_shot(a, b, alike)).or(looks)
    }

    /// What the second photo is to the first if both hold one picture.
    fn same_file(&self, a: &Facts, b: &Facts) -> Option<Kin> {
        let picture = |facts: &Facts| self.pictures.get(&facts.content);
        let details = picture(a).is_some() && picture(a) == picture(b);
        let same = (a.content == b.content).then_some(Kin::Same);
        same.or_else(|| details.then_some(Kin::Details))
    }

    fn looks_alike(&self, a: &Facts, b: &Facts) -> bool {
        let apart = a.visual.zip(b.visual).map(|(a, b)| a.distance(b));
        apart.zip(self.likeness.distance()).is_some_and(|(apart, most)| apart <= most)
    }
}

/// What makes a picture the better one: the most pixels, the best shot, a
/// date, the camera's own details, the least squeezed.
fn picture(entry: &Entry) -> impl Ord + use<> {
    let facts = &entry.facts;
    let shot = entry.quality.map(Quality::rank);
    let details = (facts.local.is_some(), facts.is_from_camera());
    (facts.shape.map(Dimensions::pixels), shot, details, facts.bytes)
}

/// What tells one press of the shutter from any other: the camera and the
/// moment, to a fraction of a second. None for a photo that does not say.
pub(crate) fn shutter(facts: &Facts) -> Option<(&str, i64, u16)> {
    let camera = facts.camera.as_ref().filter(|_| facts.is_photo())?;
    Some((camera.as_str(), facts.local?.unix(), facts.fraction?.thousandths()))
}

/// What the second photo is to the first if both are one shot.
fn same_shot(a: &Facts, b: &Facts, alike: bool) -> Option<Kin> {
    let (one, other) = (a.shape?, b.shape?);
    let whole = alike && one.aspect().is_compatible(other.aspect());
    if whole && other.pixels() < one.pixels() && same_second(a, b) {
        return Some(Kin::Smaller);
    }
    let pressed = shutter(a).is_some() && shutter(a) == shutter(b);
    let resaved = whole && other.pixels() == one.pixels();
    pressed.then_some(if resaved { Kin::Resaved } else { Kin::Edited })
}

/// Whether both are photos one camera took in one second, as all frames of
/// a burst are too.
fn same_second(a: &Facts, b: &Facts) -> bool {
    a.is_photo() && a.camera == b.camera && a.local.is_some() && a.local == b.local
}
