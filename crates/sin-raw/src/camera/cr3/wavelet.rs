//! Puts a plane together from halves of it: the lower half of the detail
//! both ways, and what is finer across, down and both ways. Every other
//! number is the low half less a quarter of the detail either side, and
//! those between are the detail and the mean of their neighbours, so the
//! same whole numbers come back that went in.

use rayon::prelude::*;

/// A plane of `width`, from its low part and what is finer across, down,
/// and both ways.
pub(super) fn joined(width: usize, low: &[i32], finer: &[Vec<i32>; 3]) -> Vec<i32> {
    let [across, down, both] = finer;
    let rows = |numbers| Rows { width, numbers };
    let (upper, lower) = (widened(width, low, across), widened(width, down, both));
    let evens = rows(&upper).with((&rows(&lower), 1), even);
    let odds = rows(&lower).with((&rows(&evens), 0), odd);
    let mut odds = odds.chunks(width);
    let rows = evens.chunks(width).flat_map(|row| [Some(row), odds.next()]);
    rows.flatten().flatten().copied().collect()
}

/// Rows of numbers.
struct Rows<'a> {
    width: usize,
    numbers: &'a [i32],
}

impl Rows<'_> {
    /// Every number with those of two of the `other` rows, the first of
    /// them so many `back`.
    fn with<N>(&self, (other, back): (&Self, usize), number: N) -> Vec<i32>
    where
        N: Fn(i32, [i32; 2]) -> i32 + Sync,
    {
        let row = |(y, row): (usize, &[i32])| {
            let beside = other.row(y.saturating_sub(back)).iter().zip(other.row(y + 1 - back));
            let pairs = row.iter().zip(beside);
            pairs.map(|(&here, (&a, &b))| number(here, [a, b])).collect::<Vec<_>>()
        };
        self.numbers.par_chunks(self.width).enumerate().flat_map_iter(row).collect()
    }

    /// Row `y`, the last one standing in for those past the end.
    fn row(&self, y: usize) -> &[i32] {
        let last = (self.numbers.len() / self.width).saturating_sub(1);
        self.numbers.get(y.min(last) * self.width..).unwrap_or_default()
    }
}

/// Rows of `width` from their low and high halves.
fn widened(width: usize, low: &[i32], high: &[i32]) -> Vec<i32> {
    let mut out = vec![0; low.len() / width.div_ceil(2) * width];
    let halves = low.par_chunks(width.div_ceil(2)).zip(high.par_chunks(width / 2));
    out.par_chunks_mut(width).zip(halves).for_each(|(row, (low, high))| widen(row, low, high));
    out
}

fn widen(row: &mut [i32], low: &[i32], high: &[i32]) {
    let beside = high.first().into_iter().chain(high).zip(high.iter().chain(high.last()));
    let evens: Vec<i32> = low.iter().zip(beside).map(|(&l, (&a, &b))| even(l, [a, b])).collect();
    let next = evens.iter().skip(1).chain(evens.last());
    let odds = high.iter().zip(evens.iter().zip(next)).map(|(&h, (&a, &b))| odd(h, [a, b]));
    row.iter_mut().skip(1).step_by(2).zip(odds).for_each(|(slot, value)| *slot = value);
    row.iter_mut().step_by(2).zip(&evens).for_each(|(slot, &value)| *slot = value);
}

const fn even(low: i32, [before, after]: [i32; 2]) -> i32 {
    low.wrapping_sub(before.wrapping_add(after).wrapping_add(2) >> 2)
}

const fn odd(high: i32, [before, after]: [i32; 2]) -> i32 {
    high.wrapping_add(before.wrapping_add(after) >> 1)
}

#[cfg(test)]
pub(super) mod tests;
