//! Colours worked on a channel at a time, without counting through them.

/// Each channel changed by `change`.
// WHY: an array's own map is called for every pixel and not worked into the loop round it
#[inline]
pub fn each<A, B>([red, green, blue]: [A; 3], change: impl Fn(A) -> B) -> [B; 3] {
    [change(red), change(green), change(blue)]
}

/// Each channel of `one` and `other` put together by `join`.
#[inline]
pub fn paired<A, B, U>(one: [A; 3], other: [B; 3], join: impl Fn(A, B) -> U) -> [U; 3] {
    let ([one_0, one_1, one_2], [other_0, other_1, other_2]) = (one, other);
    [join(one_0, other_0), join(one_1, other_1), join(one_2, other_2)]
}

/// The way from `from` to `to` by `share`, each channel straight.
#[must_use]
pub fn between<const N: usize>(mut from: [f64; N], to: [f64; N], share: f64) -> [f64; N] {
    for (value, end) in from.iter_mut().zip(to) {
        *value = (end - *value).mul_add(share, *value);
    }
    from
}

#[cfg(test)]
mod tests;
