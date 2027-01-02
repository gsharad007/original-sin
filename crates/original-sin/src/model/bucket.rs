use sin_core::{Action, Judgement, SkipReason, Verdict};

/// What the scan found a Takeout file to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    /// New to the library.
    ToImport,
    /// Maybe in the library already, for the user to decide.
    NeedsReview,
    /// In the library already.
    AlreadyHave,
    /// A copy of another Takeout file.
    Duplicate,
}

impl Bucket {
    /// Every bucket, in the order the screen lists them.
    pub const ALL: [Self; 4] =
        [Self::NeedsReview, Self::ToImport, Self::AlreadyHave, Self::Duplicate];

    /// How far down the screen lists it.
    #[must_use]
    pub(crate) fn rank(self) -> usize {
        Self::ALL.iter().position(|&bucket| bucket == self).unwrap_or(Self::ALL.len())
    }

    /// The bucket a verdict puts a file in.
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

/// Which files the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Every file.
    Everything,
    /// The files in one bucket.
    Only(Bucket),
}

impl Filter {
    /// Whether the list shows the file of this verdict.
    #[must_use]
    pub fn admits(self, judgement: &Judgement) -> bool {
        match self {
            Self::Everything => true,
            Self::Only(bucket) => bucket == Bucket::of(judgement),
        }
    }
}

/// What will become of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// The user has yet to decide.
    Pending,
    /// It will be copied.
    WillImport,
    /// It will be left out for the original.
    KeepsOriginal,
    /// It is new, and will be left out.
    LeftOut,
}

impl Stance {
    /// What the plan's action will do with the file.
    #[must_use]
    pub const fn of(action: &Action) -> Self {
        match action {
            Action::Decide { .. } => Self::Pending,
            Action::Copy(_) => Self::WillImport,
            Action::Skip { why: SkipReason::LeftOut, .. } => Self::LeftOut,
            Action::Skip { .. } => Self::KeepsOriginal,
        }
    }
}
