use std::path::Path;

use sin_core::{Action, Doubt, Judgement, SkipReason, Tier, Verdict, is_clip_of};

use crate::model::{Bucket, Stance};

pub(super) struct Row {
    pub bucket: Bucket,
    pub label: &'static str,
    pub detail: String,
}

pub(super) fn describe(judgement: &Judgement, action: &Action) -> Row {
    let bucket = Bucket::of(judgement);
    Row { bucket, label: label(bucket, Stance::of(action)), detail: detail(judgement, action) }
}

const fn label(bucket: Bucket, stance: Stance) -> &'static str {
    match (bucket, stance) {
        (Bucket::ToImport, Stance::LeftOut) => "Left out",
        (Bucket::ToImport, _) | (Bucket::Duplicate, Stance::WillImport) => "Import",
        (Bucket::AlreadyHave, _) => "Have it",
        (Bucket::Duplicate, _) => "Duplicate",
        (Bucket::NeedsReview, stance) => decided(stance),
    }
}

/// What the user made of a file in doubt.
const fn decided(stance: Stance) -> &'static str {
    match stance {
        Stance::Pending => "Needs review",
        Stance::WillImport => "Will import",
        Stance::KeepsOriginal | Stance::LeftOut => "Keeping original",
    }
}

fn detail(judgement: &Judgement, action: &Action) -> String {
    match (&judgement.verdict, action) {
        (Verdict::Covered { by, .. }, _) if is_clip_of(&judgement.takeout, by) => {
            stood_for(judgement, by)
        }
        (Verdict::Covered { by, tier }, _) => {
            let how = if *tier == Tier::Exact { "identical" } else { "same shot" };
            format!("{} ({how})", by.display())
        }
        (Verdict::Redundant { .. } | Verdict::Import, Action::Copy(job)) => {
            format!("to {}", job.to.display())
        }
        (_, Action::Skip { why: SkipReason::Redundant { of }, .. }) => stood_for(judgement, of),
        (Verdict::Review { doubt, candidates }, _) => doubt_text(*doubt, candidates.len()),
        (Verdict::Import | Verdict::Redundant { .. }, _) => String::new(),
    }
}

/// What is said of a file that another stands for.
fn stood_for(judgement: &Judgement, by: &Path) -> String {
    if is_clip_of(&judgement.takeout, by) {
        format!("the clip that {} holds", by.display())
    } else {
        format!("same file as {}", by.display())
    }
}

fn doubt_text(doubt: Doubt, candidates: usize) -> String {
    match doubt {
        Doubt::Burst => format!("same moment as {candidates} of your photos"),
        Doubt::Lookalike => format!("looks like {candidates} of your photos"),
        Doubt::Recording => format!("started with {candidates} of your videos"),
        Doubt::Poorer => "a better version of it is in this import".to_owned(),
        Doubt::Richer => "higher quality than your original".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said of a file that another in the import stands for.
    fn said_of(path: &str, by: &str) -> String {
        let judgement =
            Judgement { takeout: path.into(), verdict: Verdict::Redundant { of: by.into() } };
        let why = SkipReason::Redundant { of: by.into() };
        describe(&judgement, &Action::Skip { path: path.into(), why }).detail
    }

    #[test]
    fn a_clip_is_told_from_a_file_that_is_there_twice() {
        assert_eq!(said_of("a.MP", "a.MP.jpg"), "the clip that a.MP.jpg holds");
        assert_eq!(said_of("b/a.jpg", "a.jpg"), "same file as a.jpg");
        assert_eq!(said_of("b/a.mp4", "a.mp4"), "same file as a.mp4");
        let had = |path: &str| {
            let verdict = Verdict::Covered { by: "mine.jpg".into(), tier: Tier::Exact };
            let why = SkipReason::Covered { by: "mine.jpg".into(), tier: Tier::Exact };
            let judgement = Judgement { takeout: path.into(), verdict };
            describe(&judgement, &Action::Skip { path: path.into(), why }).detail
        };
        assert_eq!(had("a.MP"), "the clip that mine.jpg holds");
        assert_eq!(had("a.jpg"), "mine.jpg (identical)");
    }

    #[test]
    fn a_doubt_says_what_was_made_of_it() {
        let said = [Stance::Pending, Stance::WillImport, Stance::KeepsOriginal]
            .map(|stance| label(Bucket::NeedsReview, stance));
        assert_eq!(said, ["Needs review", "Will import", "Keeping original"]);
    }
}
