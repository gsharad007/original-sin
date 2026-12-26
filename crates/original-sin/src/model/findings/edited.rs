//! Leaving out the versions Google Photos edited where the original is there
//! too, for who wants only originals.

use std::collections::HashMap;

use sin_core::{Action, Choice, Facts, SkipReason, UtcSecond};

use super::Findings;

/// What Google adds to the name of an edited version.
const MARK: &str = "-edited";

/// The edited versions of an import, each with where its originals are.
#[derive(Debug)]
pub(super) struct Edited(Vec<(usize, Vec<usize>)>);

impl Edited {
    pub(super) fn of(takeout: &[Facts]) -> Self {
        let (edited, plain): (Vec<_>, Vec<_>) =
            takeout.iter().enumerate().partition(|(_, facts)| facts.is_edited());
        let mut originals = HashMap::<_, Vec<usize>>::new();
        for (at, facts) in plain {
            originals.entry(shot(facts)).or_default().push(at);
        }
        let of = |(at, facts): (usize, &Facts)| Some((at, originals.get(&shot(facts))?.clone()));
        Self(edited.into_iter().filter(|(_, facts)| facts.utc.is_some()).filter_map(of).collect())
    }
}

/// The name of the original and when it was taken, which both versions share.
fn shot(facts: &Facts) -> (String, Option<UtcSecond>) {
    let stem = facts.path().file_stem().unwrap_or_default().to_string_lossy();
    (stem.replace(MARK, "").to_lowercase(), facts.utc)
}

impl Findings {
    /// The edited versions that would come though their original does too, or
    /// is in the library.
    pub(super) fn needless(&self) -> Vec<usize> {
        let edited = self.shelves.edited.0.iter();
        let needless = edited.filter(|(at, originals)| {
            self.plan.is_open(*at)
                && self.is_coming(*at)
                && originals.iter().any(|&original| self.is_held(original))
        });
        needless.map(|(at, _)| *at).collect()
    }

    fn is_held(&self, at: usize) -> bool {
        self.is_any(at, |action| {
            let is_there = |why: &SkipReason| matches!(why, SkipReason::Covered { .. });
            matches!(action, Action::Copy(_))
                || matches!(action, Action::Skip { why, .. } if is_there(why))
        })
    }

    pub(super) fn leave_out_edited(self) -> Self {
        let edited = self.needless();
        self.with_choices(&edited, Choice::KeepOriginal)
    }
}
