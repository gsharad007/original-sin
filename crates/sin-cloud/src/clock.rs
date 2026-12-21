//! The one place this crate reads the clock; the rest is given the time.

use std::time::Instant;

/// A moment now, for measuring a span or a deadline.
#[must_use]
pub(crate) fn instant() -> Instant {
    Instant::now()
}
