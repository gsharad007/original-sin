//! Putting videos that give only universal time on the clock they were
//! taken by.
//!
//! Android phones and most cameras write when a video was made in
//! universal time only. The photos taken nearest to it that say their
//! clock's offset, in Exif or as a Takeout's times, say which clock that
//! was: a video taken abroad shows at the time there, beside the photos
//! taken with it. With no such photo within half a day, the clock of this
//! computer is used, as before.

use std::collections::HashMap;

use jiff::tz::TimeZone;
use sin_core::{Camera, Facts, LocalSecond, UtcSecond};

use crate::video::offset_then;

/// How far from a video, in seconds, photos are looked for.
const NEAR: i64 = 12 * 3600;
/// The furthest any clock is from universal time.
pub(crate) const WIDEST: i64 = 14 * 3600;
/// Clocks are offset from universal time in quarter hours.
pub(crate) const QUARTER: i64 = 900;

/// When a file whose clock is known was taken, in universal time, and how
/// far ahead its clock was.
type Known = (i64, i64);

/// The files whose clocks are known, each list sorted by universal time:
/// all of them, and those of each camera.
#[derive(Default)]
struct Clocks<'a> {
    all: Vec<Known>,
    by_camera: HashMap<&'a Camera, Vec<Known>>,
}

impl<'a> Clocks<'a> {
    fn of(facts: &'a [Facts]) -> Self {
        let mut clocks = Self::default();
        for (fact, known) in facts.iter().filter_map(|fact| Some((fact, known(fact)?))) {
            clocks.all.push(known);
            if let Some(camera) = &fact.camera {
                clocks.by_camera.entry(camera).or_default().push(known);
            }
        }
        clocks.all.sort_unstable();
        clocks.by_camera.values_mut().for_each(|known| known.sort_unstable());
        clocks
    }

    /// The offset of the file nearest in time within [`NEAR`]: one from
    /// the same camera if there is one, else any.
    fn near(&self, utc: i64, camera: Option<&Camera>) -> Option<i64> {
        let same = camera.and_then(|camera| self.by_camera.get(camera));
        same.and_then(|known| nearest(known, utc)).or_else(|| nearest(&self.all, utc))
    }
}

/// Gives every file that has only a universal time, as a video does or a
/// photo of which only the Takeout says one, the clock time of the
/// photos taken nearest to it, or else of `zone`.
pub(crate) fn settle(facts: &mut [Facts], zone: &TimeZone) {
    let found: Vec<(usize, i64)> = {
        let clocks = Clocks::of(facts);
        let unsettled = facts.iter().enumerate().filter(|(_, f)| is_unsettled(f));
        unsettled
            .filter_map(|(at, fact)| {
                let utc = fact.taken_utc()?;
                let near = clocks.near(utc.unix(), fact.camera.as_ref());
                Some((at, near.or_else(|| offset_then(utc, zone))? + utc.unix()))
            })
            .collect()
    };
    for (at, local) in found {
        if let Some(fact) = facts.get_mut(at) {
            fact.local = Some(LocalSecond::from_unix(local));
            fact.clock_guessed = true;
        }
    }
}

/// The time this computer's clock showed at `utc`, for a photo of which
/// nothing else says where it was taken.
#[must_use]
pub fn clock_here(utc: UtcSecond) -> Option<LocalSecond> {
    clock_in(utc, &TimeZone::system())
}

pub(crate) fn clock_in(utc: UtcSecond, zone: &TimeZone) -> Option<LocalSecond> {
    let offset = offset_then(utc, zone)?;
    Some(LocalSecond::from_unix(utc.unix() + offset))
}

fn is_unsettled(fact: &Facts) -> bool {
    fact.taken_utc().is_some() && (fact.local.is_none() || fact.clock_guessed)
}

/// A file whose clock and universal time are both known, its offset
/// rounded to the quarter hour; none past the widest offset.
fn known(fact: &Facts) -> Option<Known> {
    let (local, utc) = (fact.local?.unix(), fact.taken_utc()?.unix());
    let offset = (local - utc + QUARTER / 2).div_euclid(QUARTER) * QUARTER;
    (!fact.clock_guessed && offset.abs() <= WIDEST).then_some((utc, offset))
}

/// The offset of the file in `sorted` nearest to `utc`, within [`NEAR`]:
/// the one just before it or the one just after, found by halving.
fn nearest(sorted: &[Known], utc: i64) -> Option<i64> {
    let at = sorted.partition_point(|&(when, _)| when < utc);
    let before = at.checked_sub(1).and_then(|before| sorted.get(before));
    let sides = before.into_iter().chain(sorted.get(at));
    let near =
        sides.map(|&(when, offset)| ((when - utc).abs(), offset)).filter(|&(d, _)| d <= NEAR);
    near.min_by_key(|&(distance, _)| distance).map(|(_, offset)| offset)
}

#[cfg(test)]
mod tests;
