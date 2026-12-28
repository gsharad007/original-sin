use std::path::Path;

use sin_core::{Action, Doubt, Judgement, SkipReason, Verdict, is_clip_of};

use crate::model::{Bucket, Stance, Told};
use crate::text;

pub(super) struct Row {
    pub bucket: Bucket,
    pub label: &'static str,
    pub detail: String,
}

pub(super) fn describe(judgement: &Judgement, action: &Action, told: Told) -> Row {
    let bucket = Bucket::of(judgement);
    let is_copied = matches!(action, Action::Copy(_));
    let dated = told.dated.filter(|_| is_copied).map(|dated| text::date_source(dated).to_owned());
    let detail = Some(detail(judgement, action)).filter(|detail| !detail.is_empty());
    let binned = told.is_binned.then(|| "in Google's bin".to_owned());
    let detail: Vec<String> = [detail, binned, dated].into_iter().flatten().collect();
    Row { bucket, label: label(bucket, Stance::of(action)), detail: detail.join(", ") }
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
        (Verdict::Covered { by }, _) => stood_for(judgement, by),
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
        Doubt::BinnedThere if candidates == 0 => "thrown away, and not in your library".to_owned(),
        Doubt::BinnedThere => format!("thrown away, but may be {candidates} of your photos"),
        Doubt::Same | Doubt::BinnedHere | Doubt::TuckedAway | Doubt::Poorer | Doubt::Richer => {
            doubt_of_one(doubt).to_owned()
        }
    }
}

/// The doubt over a file that is beside one other.
const fn doubt_of_one(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::BinnedHere => "you have it only in your phone's bin",
        Doubt::TuckedAway => "you have it only in a hidden folder or a zip",
        Doubt::Poorer => "a better version of it is in this import",
        Doubt::Richer => "higher quality than your original",
        _ => "the same photo as yours, saved another way",
    }
}

#[cfg(test)]
mod tests {
    use sin_core::Dated;

    use super::*;

    /// What is said of a file that another in the import stands for.
    fn said_of(path: &str, by: &str) -> String {
        let judgement =
            Judgement { takeout: path.into(), verdict: Verdict::Redundant { of: by.into() } };
        let why = SkipReason::Redundant { of: by.into() };
        describe(&judgement, &Action::Skip { path: path.into(), why }, Told::default()).detail
    }

    #[test]
    fn a_clip_is_told_from_a_file_that_is_there_twice() {
        assert_eq!(said_of("a.MP", "a.MP.jpg"), "the clip that a.MP.jpg holds");
        assert_eq!(said_of("b/a.jpg", "a.jpg"), "same file as a.jpg");
        assert_eq!(said_of("b/a.mp4", "a.mp4"), "same file as a.mp4");
        let had = |path: &str| {
            let verdict = Verdict::Covered { by: "mine.jpg".into() };
            let why = SkipReason::Covered { by: "mine.jpg".into() };
            let judgement = Judgement { takeout: path.into(), verdict };
            describe(&judgement, &Action::Skip { path: path.into(), why }, Told::default()).detail
        };
        assert_eq!(had("a.MP"), "the clip that mine.jpg holds");
        assert_eq!(had("a.jpg"), "same file as mine.jpg");
    }

    #[test]
    fn a_file_says_it_is_in_a_bin_and_what_its_date_rests_on() {
        let judgement = Judgement { takeout: "a.jpg".into(), verdict: Verdict::Import };
        let said = |action: &Action, is_binned| {
            describe(&judgement, action, Told { is_binned, dated: Some(Dated::Google) }).detail
        };
        let left = Action::Skip { path: "a.jpg".into(), why: SkipReason::LeftOut };
        assert_eq!(
            (said(&left, false), said(&left, true)),
            (String::new(), "in Google's bin".into())
        );
    }

    #[test]
    fn each_doubt_has_words_of_its_own() {
        let thrown = |candidates| doubt_text(Doubt::BinnedThere, candidates);
        assert_eq!(thrown(0), "thrown away, and not in your library");
        assert_eq!(thrown(2), "thrown away, but may be 2 of your photos");
        let of_one =
            [Doubt::Same, Doubt::BinnedHere, Doubt::TuckedAway, Doubt::Poorer, Doubt::Richer];
        let said: std::collections::BTreeSet<_> = of_one.into_iter().map(doubt_of_one).collect();
        assert_eq!(said.len(), of_one.len());
        assert_eq!(doubt_text(Doubt::Richer, 1), "higher quality than your original");
    }

    #[test]
    fn a_doubt_says_what_was_made_of_it() {
        let said = [Stance::Pending, Stance::WillImport, Stance::KeepsOriginal]
            .map(|stance| label(Bucket::NeedsReview, stance));
        assert_eq!(said, ["Needs review", "Will import", "Keeping original"]);
    }
}
