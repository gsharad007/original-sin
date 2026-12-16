use sin_core::{Action, Judgement};

use super::bucket::{Bucket, Stance};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub to_import: usize,
    pub needs_review: usize,
    pub already_have: usize,
    pub duplicates: usize,
    pub undecided: usize,
    pub copies: usize,
    pub copy_bytes: u64,
}

impl Tally {
    #[must_use]
    pub fn of(judgements: &[Judgement], actions: &[Action]) -> Self {
        judgements.iter().zip(actions).fold(Self::default(), |tally, (judgement, action)| {
            tally.count(Bucket::of(judgement), action)
        })
    }

    fn count(self, bucket: Bucket, action: &Action) -> Self {
        let mut next = match bucket {
            Bucket::ToImport => Self { to_import: self.to_import + 1, ..self },
            Bucket::NeedsReview => Self { needs_review: self.needs_review + 1, ..self },
            Bucket::AlreadyHave => Self { already_have: self.already_have + 1, ..self },
            Bucket::Duplicate => Self { duplicates: self.duplicates + 1, ..self },
        };
        if Stance::of(action) == Stance::Pending {
            next.undecided += 1;
        }
        if let Action::Copy(job) = action {
            next.copies += 1;
            next.copy_bytes += job.bytes;
        }
        next
    }
}
