use sin_core::{Action, Judgement, Verdict};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    ToImport,
    NeedsReview,
    AlreadyHave,
    Duplicate,
}

impl Bucket {
    pub const ALL: [Self; 4] =
        [Self::NeedsReview, Self::ToImport, Self::AlreadyHave, Self::Duplicate];

    #[must_use]
    pub const fn of(judgement: &Judgement) -> Self {
        match judgement.verdict {
            Verdict::Import => Self::ToImport,
            Verdict::Review { .. } => Self::NeedsReview,
            Verdict::Covered { .. } => Self::AlreadyHave,
            Verdict::Redundant { .. } => Self::Duplicate,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Everything,
    Only(Bucket),
}

impl Filter {
    #[must_use]
    pub fn admits(self, judgement: &Judgement) -> bool {
        match self {
            Self::Everything => true,
            Self::Only(bucket) => bucket == Bucket::of(judgement),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Pending,
    WillImport,
    KeepsOriginal,
}

impl Stance {
    #[must_use]
    pub const fn of(action: &Action) -> Self {
        match action {
            Action::Decide { .. } => Self::Pending,
            Action::Copy(_) => Self::WillImport,
            Action::Skip { .. } => Self::KeepsOriginal,
        }
    }
}
