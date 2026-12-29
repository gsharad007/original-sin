//! The one place this crate reads the clock.

use std::time::{Instant, SystemTime};

/// A moment now, for measuring a span or a deadline.
#[must_use]
pub(crate) fn instant() -> Instant {
    Instant::now()
}

/// The time now, to compare with when a file was written.
#[must_use]
pub(crate) fn now() -> SystemTime {
    SystemTime::now()
}
