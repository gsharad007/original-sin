//! The one place this crate reads the clock; the rest is given the time.

use std::time::Instant;
#[cfg(test)]
use std::time::SystemTime;

/// The wall-clock time now.
#[cfg(test)]
#[must_use]
pub(super) fn now() -> SystemTime {
    SystemTime::now()
}

/// A moment now, for measuring a span or a deadline.
#[must_use]
pub(super) fn instant() -> Instant {
    Instant::now()
}
