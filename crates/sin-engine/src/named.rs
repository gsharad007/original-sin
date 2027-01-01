//! Dates files to import by their names, where nothing surer does.

use jiff::tz::TimeZone;
use sin_core::{Facts, LocalSecond, Named, UtcSecond, year_around};

use crate::clocks::{QUARTER, WIDEST, clock_in};
use crate::video::offset_then;

/// How many seconds Google's time may be from the one in a name of the same
/// shot, but for the clock's offset.
const LATE: i64 = 5;
const DAY: i64 = 24 * 3600;

/// Gives each file whose clock nothing says the time in its name: one of
/// which Google gives only the universal time if the two agree, and one
/// nothing else dates if it may be right.
pub(crate) fn settle(facts: &mut [Facts], zone: &TimeZone) {
    for fact in facts.iter_mut().filter(|fact| fact.local.is_none() || fact.clock_guessed) {
        let stem = fact.path().file_stem().unwrap_or_default().to_string_lossy();
        let named = Named::by(&stem);
        match fact.taken_utc() {
            Some(utc) => set_clock(fact, named, utc),
            None => date(fact, named, zone),
        }
    }
}

/// Puts a file taken then on the clock in its name.
fn set_clock(fact: &mut Facts, named: Option<Named>, utc: UtcSecond) {
    let Some(Named::At(clock)) = named else { return };
    if is_clock_at(clock, utc) {
        fact.local = Some(clock);
    }
}

/// Whether a clock somewhere showed this at that time. One that shows
/// universal time proves nothing: some programs name files by that.
fn is_clock_at(clock: LocalSecond, utc: UtcSecond) -> bool {
    let offset = clock.unix().saturating_sub(utc.unix()).saturating_abs();
    let is_offset = (QUARTER - LATE..=WIDEST + LATE).contains(&offset);
    is_offset && (offset + LATE) % QUARTER <= 2 * LATE
}

/// Dates a file by its name, and not by when an export was made, which is
/// years after the photo.
fn date(fact: &mut Facts, named: Option<Named>, zone: &TimeZone) {
    if let Some((clock, utc)) = named.and_then(|named| times(fact, named, zone)) {
        (fact.local, fact.clock_guessed, fact.named) = (Some(clock), true, Some(utc));
    } else if year_around(fact.path()).is_some_and(|year| Some(year) != changed_in(fact)) {
        fact.modified = None;
    }
}

/// The time in a file's name, by the clock and in universal time, if it may
/// be right and says more than when the file was changed.
fn times(fact: &Facts, named: Named, zone: &TimeZone) -> Option<(LocalSecond, UtcSecond)> {
    let (clock, utc) = match named {
        Named::Universal(utc) => (clock_in(utc, zone)?, utc),
        Named::At(clock) => (clock, universal(clock, zone)?),
        Named::On(noon) => (noon, universal(noon, zone)?),
    };
    let is_finer = matches!(named, Named::On(_)) && is_changed_on(fact, clock, zone);
    (!is_finer && is_likely(fact, clock, utc)).then_some((clock, utc))
}

/// The universal time at which the clock of the zone shows this.
fn universal(clock: LocalSecond, zone: &TimeZone) -> Option<UtcSecond> {
    let by = |utc| Some(UtcSecond::from_unix(clock.unix() - offset_then(utc, zone)?));
    by(by(UtcSecond::from_unix(clock.unix()))?)
}

/// Whether the file may be from then: it was not changed before, and its
/// folder is not of another year.
fn is_likely(fact: &Facts, clock: LocalSecond, utc: UtcSecond) -> bool {
    let is_before =
        fact.modified.is_none_or(|changed| utc.unix() <= changed.unix().saturating_add(DAY));
    is_before && year_around(fact.path()).is_none_or(|around| Some(around) == clock.year())
}

/// Whether the file was changed on that day, which says more than the day.
fn is_changed_on(fact: &Facts, clock: LocalSecond, zone: &TimeZone) -> bool {
    let changed = fact.modified.and_then(|changed| clock_in(changed, zone));
    changed.and_then(LocalSecond::date).is_some_and(|date| Some(date) == clock.date())
}

fn changed_in(fact: &Facts) -> Option<i32> {
    LocalSecond::from_unix(fact.modified?.unix()).year()
}

#[cfg(test)]
mod tests;
