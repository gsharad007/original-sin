use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::alike::Alike;
use crate::facts::{Facts, is_tucked_away};
use crate::hash::ContentHash;
use crate::moment::{LocalSecond, UtcSecond};
use crate::verdict::{Doubt, Judgement, Verdict};
use crate::year::year_around;

mod trashed;

use trashed::Held;
pub use trashed::only_trashed;

// WHY: a tree of paths takes two of them apart at every step to a file
type Moments<'a> = HashMap<LocalSecond, Vec<&'a Facts>>;
/// The verdict on each Takeout file judged so far, by its path.
type Verdicts<'a> = HashMap<&'a Path, Verdict>;

/// A verdict on each Takeout file, in the Takeout's order: covered by the
/// library, a copy of another Takeout file, to import, or for the user to
/// review.
///
/// Only a file whose bytes the library holds is covered. One it holds only
/// in a phone's bin, a hidden folder or a zip is not, and one that is in a
/// bin itself is not imported unasked.
#[must_use]
pub fn judge(library: &[Facts], takeout: &[Facts]) -> Vec<Judgement> {
    let (reps, mut verdicts) = collapse_copies(takeout);
    let (aside, library): (Vec<_>, Vec<_>) = library
        .iter()
        .partition(|facts| facts.name_before_trash().is_some() || is_tucked_away(facts.path()));
    let claimants = by_moment(reps.iter().copied().filter(|facts| !facts.is_trashed()));
    let rest = Held::of((&library, &aside)).settle(reps, &mut verdicts);
    let library_moments = by_moment(library.iter().copied());
    let recordings = by_second(&library);
    let looks = Alike::new(library.iter().filter_map(|facts| Some((facts.visual?, *facts))));
    for facts in rest {
        let shot = moment_verdict(facts, &library_moments, &claimants);
        let verdict = shot
            .or_else(|| lookalike_verdict(facts, &looks))
            .or_else(|| recording_verdict(facts, &recordings))
            .unwrap_or(Verdict::Import);
        let verdict = if facts.is_trashed() { trashed::doubted(verdict) } else { verdict };
        verdicts.insert(facts.path(), verdict);
    }
    in_input_order(takeout, verdicts)
}

fn in_input_order(takeout: &[Facts], mut verdicts: Verdicts<'_>) -> Vec<Judgement> {
    takeout
        .iter()
        .filter_map(|facts| {
            let verdict = verdicts.remove(facts.path())?;
            Some(Judgement { takeout: facts.path.clone(), verdict })
        })
        .collect()
}

/// What makes one of several copies stand for the rest, the least first: one
/// in use, that something beside its bytes says the time of, in the folder of
/// its year.
fn canonical_rank(facts: &Facts) -> (bool, bool, bool, usize, &Path) {
    let told = facts.google.as_ref().and_then(|google| google.taken).or(facts.named);
    let is_apart = year_around(facts.path()).is_none();
    (facts.is_trashed(), told.is_none(), is_apart, facts.path.as_os_str().len(), facts.path())
}

fn collapse_copies(takeout: &[Facts]) -> (Vec<&Facts>, Verdicts<'_>) {
    let groups = takeout.iter().fold(HashMap::<ContentHash, Vec<&Facts>>::new(), |mut acc, f| {
        acc.entry(f.content).or_default().push(f);
        acc
    });
    let mut verdicts = Verdicts::new();
    let reps = groups
        .into_values()
        .filter_map(|mut group| {
            group.sort_by_key(|facts| canonical_rank(facts));
            let (rep, copies) = group.split_first()?;
            verdicts.extend(
                copies
                    .iter()
                    .map(|copy| (copy.path(), Verdict::Redundant { of: rep.path.clone() })),
            );
            Some(*rep)
        })
        .collect();
    (reps, verdicts)
}

/// The files by all they hold: their bytes, the clip in them and what they
/// were copied from. The first file goes before others.
fn by_content<'a>(files: &[&'a Facts]) -> HashMap<ContentHash, &'a Facts> {
    files.iter().rev().fold(HashMap::new(), |mut found, facts| {
        let held = facts.clip.iter().chain(&facts.aliases).chain([&facts.content]);
        found.extend(held.map(|hash| (*hash, *facts)));
        found
    })
}

fn by_moment<'a>(files: impl Iterator<Item = &'a Facts>) -> Moments<'a> {
    files.fold(Moments::new(), |mut acc, facts| {
        if let Some(moment) = facts.moment() {
            acc.entry(moment).or_default().push(facts);
        }
        acc
    })
}

fn by_second<'a>(files: &[&'a Facts]) -> HashMap<UtcSecond, Vec<&'a Facts>> {
    let mut seconds = HashMap::<_, Vec<_>>::new();
    for facts in files.iter().filter(|facts| !facts.is_photo()) {
        facts.seconds().for_each(|second| seconds.entry(second).or_default().push(*facts));
    }
    seconds
}

/// The verdict on a video started when one of the library was: only the
/// user can tell a smaller version of it from a part cut out of it.
fn recording_verdict(
    facts: &Facts,
    recordings: &HashMap<UtcSecond, Vec<&Facts>>,
) -> Option<Verdict> {
    let then = facts.seconds().filter_map(|second| recordings.get(&second)).flatten();
    let mut same: Vec<_> = then.filter(|other| facts.recorded_alike(other)).collect();
    let mut seen = HashSet::new();
    same.retain(|other| seen.insert(other.path()));
    let candidates: Vec<_> = same.iter().map(|other| other.path.clone()).collect();
    (!candidates.is_empty()).then_some(Verdict::Review { doubt: Doubt::Recording, candidates })
}

fn shot_alike<'a>(facts: &Facts, moments: &Moments<'a>) -> Vec<&'a Facts> {
    let then = facts.moment().and_then(|moment| moments.get(&moment));
    let mut found: Vec<_> =
        then.into_iter().flatten().copied().filter(|other| facts.shot_alike(other)).collect();
    found.sort_by_key(|other| other.path());
    found
}

/// The verdict on a Takeout file shot like one in the library. It is
/// the same, or offered as a better copy, only when their pictures look
/// alike and it is the sole claimant of its owner: an exact copy already
/// matched is a claimant too, so an edited copy or a burst frame beside it
/// goes to review, as does a picture nobody could look at, or one edited
/// where the other is not.
fn moment_verdict(
    facts: &Facts,
    library: &Moments<'_>,
    claimants: &Moments<'_>,
) -> Option<Verdict> {
    let owners = shot_alike(facts, library);
    let first = owners.first()?;
    let is_only = owners.len() == 1 && is_sole_claimant(facts, first, claimants);
    let is_same = is_only && facts.looks_like(first) && facts.is_edited() == first.is_edited();
    let doubt = if is_same && facts.richer_than(first) {
        Doubt::Richer
    } else if is_same {
        Doubt::Same
    } else {
        Doubt::Burst
    };
    let candidates = owners.iter().map(|owner| owner.path.clone()).collect();
    Some(Verdict::Review { doubt, candidates })
}

fn is_sole_claimant(facts: &Facts, owner: &Facts, claimants: &Moments<'_>) -> bool {
    shot_alike(owner, claimants).iter().all(|claimant| claimant.path() == facts.path())
}

fn lookalike_verdict(facts: &Facts, looks: &Alike<&Facts>) -> Option<Verdict> {
    let mut twins: Vec<_> =
        looks.like(facts.visual?).filter(|other| facts.looks_like(other)).collect();
    let distance = |other: &Facts| facts.visual.zip(other.visual).map(|(a, b)| a.distance(b));
    twins.sort_by_key(|other| (distance(other), other.path()));
    (!twins.is_empty()).then(|| Verdict::Review {
        doubt: Doubt::Lookalike,
        candidates: twins.iter().map(|twin| twin.path.clone()).collect(),
    })
}

#[cfg(test)]
mod tests;
