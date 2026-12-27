//! What stands in for the registry where there is none.

/// Nothing: only Windows keeps this in a registry.
pub(crate) const fn offer() {}

/// Nothing, as nothing was written.
pub(crate) const fn withdraw() {}
