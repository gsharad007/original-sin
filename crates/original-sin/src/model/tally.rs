use sin_core::{Action, Judgement};

use super::brings::Brings;
use super::bucket::{Bucket, Stance};

/// The counts the findings screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Files new to the library.
    pub to_import: usize,
    /// Files in doubt.
    pub needs_review: usize,
    /// Files in the library already.
    pub already_have: usize,
    /// Copies of other Takeout files.
    pub duplicates: usize,
    /// Files in doubt the user has yet to decide.
    pub undecided: usize,
    /// Files that will be copied.
    pub copies: usize,
    /// New files the user left out.
    pub left_out: usize,
    /// The bytes that will be copied.
    pub copy_bytes: u64,
    /// The albums, people and favourites that would be added.
    pub brings: Brings,
    /// Photos of the library that Google has in its bin and nobody has
    /// flagged.
    pub binned: usize,
    /// Versions edited in Google Photos that would come though their
    /// original does too, or is in the library.
    pub edited: usize,
}

impl Tally {
    /// The counts of these verdicts and actions, in the same order.
    #[must_use]
    pub fn of(judgements: &[Judgement], actions: &[Action]) -> Self {
        judgements.iter().zip(actions).fold(Self::default(), |tally, (judgement, action)| {
            tally.count(Bucket::of(judgement), action)
        })
    }

    /// Whether there is anything to copy or to add.
    #[must_use]
    pub fn anything(&self) -> bool {
        self.copies > 0 || self.brings.any()
    }

    fn count(self, bucket: Bucket, action: &Action) -> Self {
        let mut next = match bucket {
            Bucket::ToImport => Self { to_import: self.to_import + 1, ..self },
            Bucket::NeedsReview => Self { needs_review: self.needs_review + 1, ..self },
            Bucket::AlreadyHave => Self { already_have: self.already_have + 1, ..self },
            Bucket::Duplicate => Self { duplicates: self.duplicates + 1, ..self },
        };
        next.undecided += usize::from(Stance::of(action) == Stance::Pending);
        next.left_out += usize::from(Stance::of(action) == Stance::LeftOut);
        if let Action::Copy(job) = action {
            next.copies += 1;
            next.copy_bytes += job.bytes;
        }
        next
    }
}
