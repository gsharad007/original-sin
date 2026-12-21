//! Checked arithmetic on counts. Replace this with what the crate is for.

#![forbid(unsafe_code)]

/// Adds two counts, or `None` when the sum does not fit in a `u32`.
#[must_use]
pub const fn add(left: u32, right: u32) -> Option<u32> {
    left.checked_add(right)
}

#[cfg(test)]
mod tests;
