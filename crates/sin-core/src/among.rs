//! What the Takeout's files are to one another, once each was judged
//! against the library.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::facts::Facts;
use crate::hash::ContentHash;
use crate::moment::{LocalSecond, UtcSecond};
use crate::shape::Dimensions;
use crate::verdict::{Doubt, Judgement, Verdict};

/// The verdicts, knowing also what the new files are to one another.
///
/// Where several are one photo or recording, all but the best are for the
/// user to review. A motion photo's clip that a photo to import holds goes
/// with that photo.
#[must_use]
pub fn judge_among(takeout: &[Facts], judgements: Vec<Judgement>) -> Vec<Judgement> {
    let doubted = |best: &Path| Verdict::Review {
        doubt: Doubt::Poorer,
        candidates: vec![best.to_path_buf()],
    };
    let judged = with(judgements, &|judgements| poorer(&meetings(takeout, judgements)), doubted);
    let held = |judgements: &[Judgement]| clips_held(takeout, judgements);
    with(judged, &held, |of| Verdict::Redundant { of: of.to_path_buf() })
}

/// Another file for each of some, by its path.
type Others<'a> = HashMap<&'a Path, &'a Path>;

/// The judgements, with the verdict that another file gives each one found
/// to have one.
fn with<'a>(
    mut judged: Vec<Judgement>,
    find: &dyn Fn(&[Judgement]) -> Others<'a>,
    verdict: impl Fn(&Path) -> Verdict,
) -> Vec<Judgement> {
    let found = find(&judged);
    for judgement in &mut judged {
        if let Some(other) = found.get(judgement.takeout.as_path()) {
            judgement.verdict = verdict(other);
        }
    }
    judged
}

/// The new clips that a photo to import holds, or else one in doubt, with
/// the photo.
fn clips_held<'a>(takeout: &'a [Facts], judgements: &[Judgement]) -> Others<'a> {
    let new = new_files(takeout, judgements);
    let doubted = files(takeout, judgements, |v| matches!(v, Verdict::Review { .. }));
    let holders = doubted.iter().chain(&new);
    let holders = holders.filter_map(|facts| Some((facts.clip?, facts.path())));
    let holders: HashMap<ContentHash, &Path> = holders.collect();
    let held = new.iter().filter_map(|facts| Some((facts.path(), *holders.get(&facts.content)?)));
    held.collect()
}

/// The new photos that only their looks can tell from one another.
#[must_use]
pub fn met_again(takeout: &[Facts], judgements: &[Judgement]) -> HashSet<PathBuf> {
    let meetings = meetings(takeout, judgements).into_iter().flatten();
    meetings.filter(|facts| facts.is_photo()).map(|facts| facts.path.clone()).collect()
}

fn new_files<'a>(takeout: &'a [Facts], judgements: &[Judgement]) -> Vec<&'a Facts> {
    files(takeout, judgements, |verdict| *verdict == Verdict::Import)
}

/// The files of which the verdict is one of these.
fn files<'a>(
    takeout: &'a [Facts],
    judgements: &[Judgement],
    is_wanted: impl Fn(&Verdict) -> bool,
) -> Vec<&'a Facts> {
    let wanted = judgements.iter().filter(|judgement| is_wanted(&judgement.verdict));
    let wanted: HashSet<&Path> = wanted.map(|judgement| judgement.takeout.as_path()).collect();
    takeout.iter().filter(|facts| wanted.contains(facts.path())).collect()
}

/// When a photo was taken, or a video started, and whether it was edited:
/// what someone changed on purpose is not a version of what it was.
type Meeting = (Option<LocalSecond>, Option<UtcSecond>, bool);

/// The new files that met at one moment, the best of each lot first.
fn meetings<'a>(takeout: &'a [Facts], judgements: &[Judgement]) -> Vec<Vec<&'a Facts>> {
    let mut lots = HashMap::<Meeting, Vec<&Facts>>::new();
    for (meeting, facts) in new_files(takeout, judgements).into_iter().filter_map(meeting) {
        lots.entry(meeting).or_default().push(facts);
    }
    let lots = lots.into_values().filter(|lot| lot.len() > 1);
    lots.map(best_first).collect()
}

fn meeting(facts: &Facts) -> Option<(Meeting, &Facts)> {
    let second = facts.taken_utc().filter(|_| !facts.is_photo());
    let is_known = facts.moment().is_some() || second.is_some();
    is_known.then(|| ((facts.moment(), second, facts.is_edited()), facts))
}

fn best_first(mut lot: Vec<&Facts>) -> Vec<&Facts> {
    lot.sort_by_key(|facts| Reverse(worth(facts)));
    lot
}

/// How good a version is: whole, moving, large and little squeezed.
fn worth(facts: &Facts) -> (bool, bool, u64, u64, Reverse<&Path>) {
    let pixels = facts.shape.map_or(0, Dimensions::pixels);
    (!facts.cut_short, facts.clip.is_some(), pixels, facts.bytes, Reverse(facts.path()))
}

/// The new files of which there is a better version, with the best.
fn poorer<'a>(meetings: &[Vec<&'a Facts>]) -> Others<'a> {
    let mut poorer = Others::new();
    for lot in meetings {
        for (at, facts) in lot.iter().enumerate() {
            let better = lot.iter().take(at).find(|better| is_version(facts, better));
            poorer.extend(better.map(|better| (facts.path(), better.path())));
        }
    }
    poorer
}

/// Whether the two show the same, one of them better or both by the same
/// name: frames of a burst look alike too.
fn is_version(facts: &Facts, better: &Facts) -> bool {
    let is_shot = facts.shot_alike(better) && facts.looks_like(better);
    let is_named = facts.path.file_name() == better.path.file_name();
    (is_shot && (is_named || better.richer_than(facts))) || facts.recorded_alike(better)
}

#[cfg(test)]
mod tests;
