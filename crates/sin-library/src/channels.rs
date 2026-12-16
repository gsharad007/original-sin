//! Colours worked on a channel at a time, without counting through them.

/// Each channel of `one` and `other` put together by `join`.
pub(crate) fn paired<A, B, U>(one: [A; 3], other: [B; 3], join: impl Fn(A, B) -> U) -> [U; 3] {
    let ([one_0, one_1, one_2], [other_0, other_1, other_2]) = (one, other);
    [join(one_0, other_0), join(one_1, other_1), join(one_2, other_2)]
}

/// The way from `from` to `to` by `share`, each channel straight.
pub(crate) fn between<const N: usize>(mut from: [f64; N], to: [f64; N], share: f64) -> [f64; N] {
    for (value, end) in from.iter_mut().zip(to) {
        *value = (end - *value).mul_add(share, *value);
    }
    from
}

#[cfg(test)]
mod tests;
