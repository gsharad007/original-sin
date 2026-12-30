//! Sharpening: an unsharp mask, each pixel pushed away from its blurred
//! surroundings.

use super::chain::Tool;
use super::tile::{Tile, held};

/// The unsharp mask.
pub(super) struct Sharpen(f32);

impl Sharpen {
    pub(super) fn new(amount: u8) -> Option<Self> {
        (amount > 0).then(|| Self(f32::from(amount) / 50.0))
    }
}

impl Tool for Sharpen {
    fn margin(&self) -> u32 {
        3
    }

    fn work(&self, tile: &mut Tile) {
        let width = tile.width();
        for plane in &mut tile.rgb {
            let soft = soft(plane.clone(), width);
            pushed(plane, &soft, self.0);
        }
    }
}

/// Pushes each level away from its blurred surroundings by `share` of how
/// far off them it is.
fn pushed(plane: &mut [f32], soft: &[f32], share: f32) {
    for (level, blur) in plane.iter_mut().zip(soft) {
        *level = held((*level - blur).mul_add(share, *level));
    }
}

/// A Gaussian of about 1.2 pixels, from its middle out to one side, in
/// 256ths, which sums to 256.
const SOFT: [f32; 4] = [86.0 / 256.0, 60.0 / 256.0, 21.0 / 256.0, 4.0 / 256.0];

/// A plane blurred a little: across each row, then down each column, a
/// whole row at a time. Past an edge, the edge's values carry on.
fn soft(mut plane: Vec<f32>, width: usize) -> Vec<f32> {
    let mut padded = Vec::with_capacity(width + 6);
    for row in plane.chunks_mut(width) {
        let ends = [row.first(), row.last()].map(|end| end.copied().unwrap_or_default());
        padded.clear();
        padded.extend([ends[0]; 3].iter().chain(row.iter()).chain(&[ends[1]; 3]));
        let tap = |tap: usize| padded.get(tap..).unwrap_or_default();
        weighed(row, std::array::from_fn(tap));
    }
    let rows: Vec<&[f32]> = plane.chunks(width).collect();
    let mut down = vec![0.0; plane.len()];
    for (y, out) in down.chunks_mut(width).enumerate() {
        let tap = |tap: usize| rows.get((y + tap).saturating_sub(3).min(rows.len() - 1));
        weighed(out, std::array::from_fn(|index| tap(index).copied().unwrap_or_default()));
    }
    down
}

/// [`SOFT`] laid over seven lines of values, into `out`.
fn weighed(out: &mut [f32], [first, second, third, middle, fifth, sixth, last]: [&[f32]; 7]) {
    let outer = first.iter().zip(last).zip(second.iter().zip(sixth));
    let taps = outer.zip(third.iter().zip(fifth)).zip(middle);
    for (slot, (((far, between), near), middle)) in out.iter_mut().zip(taps) {
        let near = SOFT[1].mul_add(near.0 + near.1, SOFT[0] * middle);
        *slot = SOFT[3].mul_add(far.0 + far.1, SOFT[2].mul_add(between.0 + between.1, near));
    }
}

#[cfg(test)]
mod tests;
