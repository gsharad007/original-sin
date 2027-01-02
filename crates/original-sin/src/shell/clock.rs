//! The one place this crate reads the clock; the rest is given the time.

#[cfg(test)]
use std::time::SystemTime;
use std::time::{Duration, Instant};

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

/// Tells whether this much time from now is still not over.
pub(super) fn span(long: Duration) -> impl Fn() -> bool {
    let began = instant();
    move || began.elapsed() < long
}
