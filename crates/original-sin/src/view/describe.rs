use sin_core::{Action, Doubt, Judgement, Tier, Verdict};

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
        (Bucket::ToImport, _) => "Import",
        (Bucket::AlreadyHave, _) => "Have it",
        (Bucket::Duplicate, _) => "Duplicate",
        (Bucket::NeedsReview, Stance::Pending) => "Needs review",
        (Bucket::NeedsReview, Stance::WillImport) => "Will import",
        (Bucket::NeedsReview, Stance::KeepsOriginal) => "Keeping original",
    }
}

fn detail(judgement: &Judgement, action: &Action) -> String {
    match (&judgement.verdict, action) {
        (Verdict::Covered { by, tier }, _) => {
            let how = if *tier == Tier::Exact { "identical" } else { "same shot" };
            format!("{} ({how})", by.display())
        }
        (Verdict::Redundant { of }, _) => format!("same file as {}", of.display()),
        (Verdict::Review { doubt, candidates }, _) => doubt_text(*doubt, candidates.len()),
        (Verdict::Import, Action::Copy(job)) => format!("to {}", job.to.display()),
        (Verdict::Import, _) => String::new(),
    }
}

fn doubt_text(doubt: Doubt, candidates: usize) -> String {
    match doubt {
        Doubt::Burst => format!("same moment as {candidates} of your photos"),
        Doubt::Lookalike => format!("looks like {candidates} of your photos"),
        Doubt::Richer => "higher quality than your original".to_owned(),
    }
}
