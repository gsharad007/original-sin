//! Highlights: the best and most varied photos of any set.
//!
//! They are picked as phones pick them for their memories. What the user
//! loved comes first; then the best
//! of each stretch of time, so a week shows every day and a busy day more;
//! one of each burst or set of look-alikes; and never what was rejected,
//! nor, unless loved, blurry photos, shut eyes, screenshots or documents.

use std::cmp::Reverse;

use foldhash::{HashMap, HashMapExt as _, HashSet};
use rayon::slice::ParallelSliceMut as _;
use sin_cast::{NearestFrom, SaturatingFrom};

use crate::entry::Entry;
use crate::meta::Flag;
use crate::spread::picked;

/// The fewest highlights a set gives, when it has that many photos.
pub const FEWEST: usize = 12;
/// The most highlights a set gives.
pub const MOST: usize = 500;
/// Photos with this many stars or more are loved, as favourites and picks are.
const LOVED_STARS: u8 = 4;

/// How many highlights a set of `count` photos gives: three times its
/// square root, so 100 photos give 30 and 10,000 give 300.
#[must_use]
pub fn how_many(count: usize) -> usize {
    let wanted = usize::saturating_from((3.0 * f64::nearest_from(count).sqrt()).ceil());
    wanted.clamp(FEWEST, MOST).min(count)
}

/// How good a photo looks as a highlight. What the user said of it counts
/// most; a photo with people, edited or captioned counts more; blur, shut
/// eyes, screenshots and documents count against it.
#[must_use]
pub fn score(entry: &Entry) -> i32 {
    let meta = &entry.meta;
    let shows = |word: &str| entry.things.iter().any(|thing| thing == word);
    let mut score = 2 * i32::from(meta.rating.stars())
        + 6 * i32::from(meta.favorite)
        + 5 * i32::from(meta.flag == Flag::Picked)
        + i32::from(meta.label.is_some())
        + i32::from(meta.caption.is_some())
        + 2 * i32::from(!meta.develop.is_untouched())
        + 2 * i32::from(!meta.people.is_empty())
        + i32::from(shows("people"));
    if let Some(quality) = entry.quality {
        score -= 6 * i32::from(quality.is_blurry()) + 4 * i32::from(quality.has_closed_eyes());
    }
    if shows("screenshot") || shows("document") {
        score -= 8;
    }
    score
}

/// Whether the user marked a photo as one they love.
fn loved(entry: &Entry) -> bool {
    let meta = &entry.meta;
    meta.favorite || meta.flag == Flag::Picked || meta.rating.stars() >= LOVED_STARS
}

/// A photo that may be a highlight, with what decides whether it is.
struct Candidate {
    at: usize,
    /// Better photos sort later: by score, then open eyes, then sharpness.
    rank: (i32, bool, u16),
    is_loved: bool,
    /// When it was taken; photos that do not say come last.
    moment: (bool, Option<i64>),
}

impl Candidate {
    /// None for a photo that was rejected.
    fn of(at: usize, entry: &Entry) -> Option<Self> {
        let quality = entry.quality.unwrap_or_default();
        let moment = entry.moment();
        (!entry.is_rejected()).then(|| Self {
            at,
            rank: (score(entry), !quality.has_closed_eyes(), quality.sharpness),
            is_loved: loved(entry),
            moment: (moment.is_none(), moment),
        })
    }

    /// Better photos sort later, and the earlier of two alike.
    const fn order(&self) -> ((i32, bool, u16), Reverse<usize>) {
        (self.rank, Reverse(self.at))
    }
}

/// The highlights of `chosen`, in its order. `alike` are sets of photos
/// close enough that one of each will do, such as bursts and look-alikes.
#[must_use]
pub fn pick(entries: &[Entry], chosen: &[usize], alike: &[Vec<usize>]) -> Vec<usize> {
    let wanted = how_many(chosen.len());
    let open = picked(chosen, |_, &at| Candidate::of(at, entries.get(at)?));
    let mut candidates = one_of_each(open, alike);
    let loved = candidates.iter().filter(|photo| photo.is_loved).collect();
    let mut kept: HashSet<usize> = best(loved, wanted).collect();
    candidates.par_sort_unstable_by_key(|photo| (photo.moment, photo.at));
    let extra = best_of_each_stretch(&candidates, wanted, &kept);
    kept.extend(best(extra, wanted.saturating_sub(kept.len())));
    chosen.iter().copied().filter(|at| kept.contains(at)).collect()
}

/// The best `most` of these photos.
fn best(mut photos: Vec<&Candidate>, most: usize) -> impl Iterator<Item = usize> {
    photos.sort_unstable_by_key(|photo| Reverse(photo.order()));
    photos.into_iter().take(most).map(|photo| photo.at)
}

/// These photos, keeping only the best of each set of alike photos.
fn one_of_each(mut open: Vec<Candidate>, alike: &[Vec<usize>]) -> Vec<Candidate> {
    let sets = alike.iter().enumerate();
    let set_of: HashMap<usize, usize> =
        sets.flat_map(|(set, members)| members.iter().map(move |&member| (member, set))).collect();
    let mut best: HashMap<usize, &Candidate> = HashMap::new();
    for photo in &open {
        let Some(&set) = set_of.get(&photo.at) else { continue };
        let kept = best.entry(set).or_insert(photo);
        if photo.order() > kept.order() {
            *kept = photo;
        }
    }
    let best: HashMap<usize, usize> =
        best.into_iter().map(|(set, photo)| (set, photo.at)).collect();
    open.retain(|photo| set_of.get(&photo.at).is_none_or(|set| best.get(set) == Some(&photo.at)));
    open
}

/// The best photo of each of `wanted` stretches of time, each holding as
/// many photos as the next or one fewer, that holds none of `kept`; none
/// of a stretch whose best counts against itself.
fn best_of_each_stretch<'a>(
    by_time: &'a [Candidate],
    wanted: usize,
    kept: &HashSet<usize>,
) -> Vec<&'a Candidate> {
    let stretches = wanted.min(by_time.len());
    let bounds = |stretch: usize| stretch * by_time.len() / stretches.max(1);
    (0..stretches)
        .map(|stretch| by_time.get(bounds(stretch)..bounds(stretch + 1)).unwrap_or_default())
        .filter(|stretch| !stretch.iter().any(|photo| kept.contains(&photo.at)))
        .filter_map(|stretch| stretch.iter().max_by_key(|photo| photo.order()))
        .filter(|Candidate { rank: (score, ..), .. }| *score >= 0)
        .collect()
}

#[cfg(test)]
mod tests;
