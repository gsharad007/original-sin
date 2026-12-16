#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

#[doc = include_str!("../docs/add.md")]
#[must_use]
pub const fn add(left: u32, right: u32) -> Option<u32> {
    left.checked_add(right)
}

#[cfg(test)]
mod tests;
