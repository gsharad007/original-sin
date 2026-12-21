//! The one place this crate reads the clock; the rest is given the time.

use std::time::{Instant, SystemTime};

/// The wall-clock time now.
#[must_use]
pub fn now() -> SystemTime {
    SystemTime::now()
}

/// A moment now, for measuring a span or a deadline.
#[must_use]
pub fn instant() -> Instant {
    Instant::now()
}
