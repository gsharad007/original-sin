use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Exact,
    Moment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    Burst,
    Lookalike,
    Richer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Verdict {
    Covered { by: PathBuf, tier: Tier },
    Redundant { of: PathBuf },
    Import,
    Review { doubt: Doubt, candidates: Vec<PathBuf> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judgement {
    pub takeout: PathBuf,
    pub verdict: Verdict,
}
