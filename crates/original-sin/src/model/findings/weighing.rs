//! What the copies chosen would add to photos besides themselves. With a
//! hundred thousand files that takes longer than a key press may, so it is
//! worked out beside the screen, and at the latest before copying.

use std::sync::Arc;

use sin_core::{Action, Gains};
use sin_engine::Scan;

use super::Findings;
use crate::model::Screen;
use crate::model::brings::Brings;
use crate::model::command::Cmd;
use crate::model::tally::Tally;

/// How far the gains are behind the choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Weighing {
    /// They are those of the choices now.
    Done,
    /// They are being worked out.
    UnderWay,
    /// They are being worked out, for choices that have changed since.
    Outdated,
}

impl Findings {
    /// The findings with their numbers, the gains among them. Gains still
    /// being worked out are then of earlier choices.
    pub(super) fn weighed(self) -> Self {
        let gains = gains_of(&self.scan, &self.actions);
        let is_done = self.weighing == Weighing::Done;
        let weighing = if is_done { Weighing::Done } else { Weighing::Outdated };
        Self { weighing, ..self.counted() }.bringing(gains)
    }

    /// The findings with their numbers but for the gains, which stay those
    /// of before.
    pub(super) fn counted(self) -> Self {
        let tally = Tally::of(&self.scan.judgements, &self.actions);
        let edited = self.needless().len();
        let Tally { brings, binned, .. } = self.tally;
        Self { tally: Tally { brings, binned, edited, ..tally }, ..self }
    }

    pub(super) fn bringing(self, gains: Gains) -> Self {
        let all = Brings::of(&gains);
        let rejected = if self.rejects_binned { all.rejected } else { 0 };
        let brings = Brings { rejected, ..all };
        Self { tally: Tally { brings, binned: all.rejected, ..self.tally }, gains, ..self }
    }

    /// With the library's photos that are in Google's bin rejected, or not.
    pub(super) fn rejecting_binned(self, rejects_binned: bool) -> Self {
        let gains = self.gains.clone();
        Self { rejects_binned, ..self }.bringing(gains)
    }

    /// What is to be added: that a photo is in Google's bin only if the user
    /// has such photos rejected.
    pub(super) fn gains_wanted(&self) -> Gains {
        let mut gains = self.gains.clone();
        for extras in gains.values_mut() {
            extras.is_trashed &= self.rejects_binned;
        }
        gains.retain(|_, extras| !extras.is_empty());
        gains
    }

    /// With the gains of the choices now, whatever is still being worked
    /// out.
    pub(super) fn settled(self) -> Self {
        if self.weighing == Weighing::Done { self } else { self.weighed() }
    }

    /// Has the gains worked out, unless they already are being.
    pub(super) fn weigh(self) -> (Self, Option<Cmd>) {
        if self.weighing != Weighing::Done {
            return (Self { weighing: Weighing::Outdated, ..self }, None);
        }
        let command = Cmd::Weigh(Arc::clone(&self.scan), Arc::clone(&self.actions));
        (Self { weighing: Weighing::UnderWay, ..self }, Some(command))
    }

    /// Takes the gains worked out, or has them worked out again for the
    /// choices made since.
    pub(super) fn gained(self, gains: Gains) -> (Screen, Vec<Cmd>) {
        let (next, again) = match self.weighing {
            Weighing::Done => (self, None),
            Weighing::UnderWay => (Self { weighing: Weighing::Done, ..self }.bringing(gains), None),
            Weighing::Outdated => Self { weighing: Weighing::Done, ..self }.weigh(),
        };
        (Screen::Findings(Box::new(next)), again.into_iter().collect())
    }
}

/// What carrying out these actions adds to the library's photos.
#[must_use]
pub fn gains_of(scan: &Scan, actions: &[Action]) -> Gains {
    scan.keepsakes.gains(&scan.judgements, actions)
}
