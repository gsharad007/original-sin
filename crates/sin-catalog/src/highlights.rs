//! Highlights: the best and most varied photos of any set.
//!
//! They are picked as phones pick them for their memories. What the user
//! loved comes first; then the best
//! of each stretch of time, so a week shows every day and a busy day more;
//! one of each burst or set of look-alikes; and never what was rejected,
//! nor, unless loved, blurry photos, shut eyes, screenshots or documents.

use std::collections::{BTreeSet, HashMap};

use crate::entry::Entry;
use crate::meta::Flag;
use sin_cast::{NearestFrom, SaturatingFrom};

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

/// Better photos sort later: by score, then open eyes, then sharpness.
fn rank(entry: &Entry) -> (i32, bool, u16) {
    let quality = entry.quality.unwrap_or_default();
    (score(entry), !quality.has_closed_eyes(), quality.sharpness)
}

/// The highlights of `chosen`, in its order. `alike` are sets of photos
/// close enough that one of each will do, such as bursts and look-alikes.
#[must_use]
pub fn pick(entries: &[Entry], chosen: &[usize], alike: &[Vec<usize>]) -> Vec<usize> {
    let wanted = how_many(chosen.len());
    let candidates = one_of_each(entries, chosen, alike);
    let mut loved: Vec<usize> =
        candidates.iter().copied().filter(|&at| entries.get(at).is_some_and(loved)).collect();
    loved.sort_by_key(|&at| std::cmp::Reverse((entries.get(at).map(rank), std::cmp::Reverse(at))));
    loved.truncate(wanted);
    let mut kept: BTreeSet<usize> = loved.into_iter().collect();
    let mut extra = best_of_each_stretch(entries, &candidates, wanted, &kept);
    extra.sort_by_key(|&at| std::cmp::Reverse((entries.get(at).map(rank), std::cmp::Reverse(at))));
    extra.truncate(wanted.saturating_sub(kept.len()));
    kept.extend(extra);
    chosen.iter().copied().filter(|at| kept.contains(at)).collect()
}

/// The photos of `chosen` that are not rejected, keeping only the best of
/// each set of alike photos.
fn one_of_each(entries: &[Entry], chosen: &[usize], alike: &[Vec<usize>]) -> Vec<usize> {
    let set_of: HashMap<usize, usize> = alike
        .iter()
        .enumerate()
        .flat_map(|(set, members)| members.iter().map(move |&member| (member, set)))
        .collect();
    let open: Vec<usize> = chosen
        .iter()
        .copied()
        .filter(|&at| entries.get(at).is_some_and(|e| e.meta.flag != Flag::Rejected))
        .collect();
    let best = best_of_each(entries, &open, &set_of);
    open.into_iter()
        .filter(|at| set_of.get(at).is_none_or(|set| best.get(set) == Some(at)))
        .collect()
}

/// The best of `open` in each set, by rank, the earlier of two alike.
fn best_of_each(
    entries: &[Entry],
    open: &[usize],
    set_of: &HashMap<usize, usize>,
) -> HashMap<usize, usize> {
    let key = |at: usize| (entries.get(at).map(rank), std::cmp::Reverse(at));
    let mut best: HashMap<usize, usize> = HashMap::new();
    for &at in open {
        let Some(&set) = set_of.get(&at) else { continue };
        if best.get(&set).is_none_or(|&was| key(at) > key(was)) {
            best.insert(set, at);
        }
    }
    best
}

/// The best photo of each of `wanted` stretches of time, each holding as
/// many photos as the next or one fewer, that holds none of `kept`; none
/// of a stretch whose best counts against itself.
fn best_of_each_stretch(
    entries: &[Entry],
    candidates: &[usize],
    wanted: usize,
    kept: &BTreeSet<usize>,
) -> Vec<usize> {
    let mut by_time = candidates.to_vec();
    by_time.sort_by_key(|&at| (entries.get(at).map(|e| (e.moment().is_none(), e.moment())), at));
    let stretches = wanted.min(by_time.len());
    let bounds = |stretch: usize| stretch * by_time.len() / stretches.max(1);
    (0..stretches)
        .map(|stretch| by_time.get(bounds(stretch)..bounds(stretch + 1)).unwrap_or_default())
        .filter(|stretch| !stretch.iter().any(|at| kept.contains(at)))
        .filter_map(|stretch| {
            stretch
                .iter()
                .copied()
                .max_by_key(|&at| (entries.get(at).map(rank), std::cmp::Reverse(at)))
        })
        .filter(|&at| entries.get(at).is_some_and(|e| score(e) >= 0))
        .collect()
}

#[cfg(test)]
mod tests;
