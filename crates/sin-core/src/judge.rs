use std::collections::BTreeMap;
use std::path::Path;

use crate::alike::Alike;
use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::moment::{LocalSecond, UtcSecond};
use crate::verdict::{Doubt, Judgement, Tier, Verdict};

type Moments<'a> = BTreeMap<LocalSecond, Vec<&'a Facts>>;

/// A verdict on each Takeout file, in the Takeout's order: covered by the
/// library, a copy of another Takeout file, to import, or for the user to
/// review.
#[must_use]
pub fn judge(library: &[Facts], takeout: &[Facts]) -> Vec<Judgement> {
    let (reps, mut verdicts) = collapse_copies(takeout);
    let claimants = by_moment(reps.iter().copied());
    let rest = split_exact(library, reps, &mut verdicts);
    let library_moments = by_moment(library.iter());
    let recordings = by_second(library);
    let looks = Alike::new(library.iter().filter_map(|facts| Some((facts.visual?, facts))));
    for facts in rest {
        let verdict = moment_verdict(facts, &library_moments, &claimants)
            .or_else(|| lookalike_verdict(facts, &looks))
            .or_else(|| recording_verdict(facts, &recordings))
            .unwrap_or(Verdict::Import);
        verdicts.insert(facts.path(), verdict);
    }
    in_input_order(takeout, verdicts)
}

fn in_input_order<'a>(
    takeout: &'a [Facts],
    mut verdicts: BTreeMap<&'a Path, Verdict>,
) -> Vec<Judgement> {
    takeout
        .iter()
        .filter_map(|facts| {
            let verdict = verdicts.remove(facts.path())?;
            Some(Judgement { takeout: facts.path.clone(), verdict })
        })
        .collect()
}

fn canonical_rank(facts: &Facts) -> (bool, usize, &Path) {
    let on_timeline = facts
        .path
        .components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with("Photos from "));
    (!on_timeline, facts.path.as_os_str().len(), facts.path())
}

fn collapse_copies(takeout: &[Facts]) -> (Vec<&Facts>, BTreeMap<&Path, Verdict>) {
    let groups = takeout.iter().fold(BTreeMap::<ContentHash, Vec<&Facts>>::new(), |mut acc, f| {
        acc.entry(f.content).or_default().push(f);
        acc
    });
    let mut verdicts = BTreeMap::new();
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

fn split_exact<'a>(
    library: &[Facts],
    reps: Vec<&'a Facts>,
    verdicts: &mut BTreeMap<&'a Path, Verdict>,
) -> Vec<&'a Facts> {
    let index = library.iter().rev().fold(BTreeMap::new(), |mut acc, f| {
        f.clip.iter().chain(&f.aliases).chain([&f.content]).for_each(|hash| {
            acc.insert(*hash, f);
        });
        acc
    });
    let (covered, rest): (Vec<_>, Vec<_>) =
        reps.into_iter().partition(|facts| index.contains_key(&facts.content));
    verdicts.extend(covered.into_iter().filter_map(|facts| {
        let by = index.get(&facts.content)?.path.clone();
        Some((facts.path(), Verdict::Covered { by, tier: Tier::Exact }))
    }));
    rest
}

fn by_moment<'a>(files: impl Iterator<Item = &'a Facts>) -> Moments<'a> {
    files.fold(Moments::new(), |mut acc, facts| {
        if let Some(moment) = facts.moment() {
            acc.entry(moment).or_default().push(facts);
        }
        acc
    })
}

fn by_second(files: &[Facts]) -> BTreeMap<UtcSecond, Vec<&Facts>> {
    let mut seconds = BTreeMap::<_, Vec<_>>::new();
    for facts in files.iter().filter(|facts| !facts.is_photo()) {
        seconds.entry(facts.utc).or_default().push(facts);
    }
    seconds.into_iter().filter_map(|(utc, facts)| Some((utc?, facts))).collect()
}

/// The verdict on a video started when one of the library was: only the
/// user can tell a smaller version of it from a part cut out of it.
fn recording_verdict(
    facts: &Facts,
    recordings: &BTreeMap<UtcSecond, Vec<&Facts>>,
) -> Option<Verdict> {
    let same = recordings.get(&facts.utc?)?.iter().filter(|other| facts.recorded_alike(other));
    let candidates: Vec<_> = same.map(|other| other.path.clone()).collect();
    (!candidates.is_empty()).then_some(Verdict::Review { doubt: Doubt::Recording, candidates })
}

fn shot_alike<'a>(facts: &Facts, moments: &Moments<'a>) -> Vec<&'a Facts> {
    let mut found: Vec<_> = facts
        .moment()
        .and_then(|moment| moments.get(&moment))
        .into_iter()
        .flatten()
        .copied()
        .filter(|other| facts.shot_alike(other))
        .collect();
    found.sort_by_key(|other| other.path());
    found
}

/// The verdict on a Takeout file shot like one in the library. It is
/// covered, or offered as a better copy, only when their pictures look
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
    let is_only = owners.len() == 1 && shot_alike(first, claimants).len() == 1;
    let is_same = is_only && facts.looks_like(first) && facts.is_edited() == first.is_edited();
    Some(if is_same && facts.richer_than(first) {
        Verdict::Review { doubt: Doubt::Richer, candidates: vec![first.path.clone()] }
    } else if is_same {
        Verdict::Covered { by: first.path.clone(), tier: Tier::Moment }
    } else {
        Verdict::Review {
            doubt: Doubt::Burst,
            candidates: owners.iter().map(|owner| owner.path.clone()).collect(),
        }
    })
}

fn lookalike_verdict(facts: &Facts, looks: &Alike<&Facts>) -> Option<Verdict> {
    let mut twins: Vec<_> =
        looks.like(facts.visual?).filter(|other| facts.looks_like(other)).collect();
    twins.sort_by_key(|other| {
        (facts.visual.zip(other.visual).map(|(a, b)| a.distance(b)), other.path())
    });
    (!twins.is_empty()).then(|| Verdict::Review {
        doubt: Doubt::Lookalike,
        candidates: twins.iter().map(|twin| twin.path.clone()).collect(),
    })
}
