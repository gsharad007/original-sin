//! Noise reduction: brightness smoothed a little and colour a lot, both
//! along the brightness's edges. Colour is smoothed at half the size, as
//! the eye sees colour noise more and colour detail less.

use sin_cast::{NearestFrom, SaturatingFrom};

use super::field::across_at;
use super::{FULL, Field, LUMA, Window, brightness, lights};
use crate::develop::chain::Tool;
use crate::develop::tile::{Tile, recoloured};

/// The noise smoothed away at the strongest, in levels,
/// for a picture at full size.
const MOST_NOISE: f32 = 0.06 * FULL;
/// How far it reaches for brightness and for colour, in pixels of the
/// picture at full size.
const REACH: (f64, f64) = (2.0, 6.0);
/// The variance of brightness below which colour is averaged.
const FLAT: f32 = 4e-4 * FULL * FULL;

/// Noise smoothed away.
pub(in crate::develop) struct Noise {
    strength: f32,
    /// The variance of brightness taken for noise.
    variance: f32,
    /// How far it reaches for brightness and for colour, in pixels.
    reach: (usize, usize),
    /// How many pixels across make one of the picture colour is smoothed on.
    block: usize,
}

impl Noise {
    /// Noise smoothed by `amount` from 1 to 100, for a picture `scale`
    /// times its full size: smaller pictures have had their noise averaged
    /// already, and need less reach.
    pub(in crate::develop) fn new(amount: u8, scale: f64) -> Option<Self> {
        let strength = f32::from(amount.min(100)) / 100.0;
        let noise = MOST_NOISE * strength * f32::nearest_from(scale.min(1.0));
        let pixels = |reach: f64| usize::saturating_from((reach * scale).round().clamp(1.0, 64.0));
        let reach = (pixels(REACH.0), pixels(REACH.1));
        let block = if reach.1 > 3 { 2 } else { 1 };
        (amount > 0).then_some(Self { strength, variance: noise * noise, reach, block })
    }

    /// Red and blue less the brightness, smoothed: how much of the
    /// brightness, and how much more, makes each.
    fn colour(&self, [light, red, blue]: [&[f32]; 3], width: usize) -> Field<4> {
        let small =
            |plane: &[f32]| if self.block > 1 { halved(plane, width) } else { plane.to_vec() };
        let across = width.div_ceil(self.block);
        let light = small(light);
        let guide = Window { width: across, radius: self.reach.1 / self.block }.guide(&light);
        let [[red, more_red], [blue, more_blue]] =
            [red, blue].map(|plane| guide.lines(&small(plane), FLAT));
        Field::new([red, more_red, blue, more_blue], across)
    }

    /// Red, green and blue again: the brightness smoothed along its line,
    /// the colour part way to its smoothed one, and green as what the two
    /// leave.
    fn mixed(
        &self,
        rgb: [f32; 3],
        [slope, more, red, more_red, blue, more_blue]: [f32; 6],
    ) -> [f32; 3] {
        let light = brightness(rgb);
        let smooth = slope.mul_add(light, more);
        let mixed = |was: f32, now: f32| (now - was).mul_add(self.strength, was) + smooth;
        let red = mixed(rgb[0] - light, red.mul_add(light, more_red));
        let blue = mixed(rgb[2] - light, blue.mul_add(light, more_blue));
        let green = LUMA[2].mul_add(-blue, LUMA[0].mul_add(-red, smooth)) / LUMA[1];
        [red, green, blue]
    }
}

impl Tool for Noise {
    fn margin(&self) -> u32 {
        u32::saturating_from(2 * (self.reach.0.max(self.reach.1) + self.block))
    }

    fn work(&self, tile: &mut Tile) {
        let (width, light) = (tile.width(), lights(tile));
        let [red, _, blue] = tile.rgb.each_ref().map(|plane| less(plane, &light));
        let colour = self.colour([&light, &red, &blue], width);
        let [slopes, offsets] =
            Window { width, radius: self.reach.0 }.guide(&light).own_lines(self.variance);
        let step = 1.0 / f32::nearest_from(self.block);
        let middle = |at: u32| f32::nearest_from(at) + 0.5;
        let columns: Vec<f32> = (0..tile.part.size.0).map(middle).collect();
        let places = across_at(&columns, step);
        let mut colours = [const { Vec::new() }; 4];
        let lines = slopes.chunks(width).zip(offsets.chunks(width)).zip(0_u32..);
        for (row, ((slopes, offsets), y)) in tile.rows().zip(lines) {
            colour.along(middle(y).mul_add(step, -0.5), &places, &mut colours);
            let [red, more_red, blue, more_blue] = &colours;
            let beside = [slopes, offsets, red, more_red, blue, more_blue];
            recoloured(row, (&columns, beside), |_, rgb, lines| self.mixed(rgb, lines));
        }
    }
}

/// One plane less another.
fn less(plane: &[f32], other: &[f32]) -> Vec<f32> {
    plane.iter().zip(other).map(|(value, other)| value - other).collect()
}

/// Each square of four values averaged into one. Past the right and bottom
/// edges, the edge's values count again.
fn halved(plane: &[f32], width: usize) -> Vec<f32> {
    let mut small = Vec::with_capacity(plane.len());
    for rows in plane.chunks(2 * width) {
        let (upper, lower) = rows.split_at(width.min(rows.len()));
        let lower = if lower.is_empty() { upper } else { lower };
        averaged(upper.as_chunks(), lower.as_chunks(), &mut small);
    }
    small
}

/// The averages of the squares two rows make, each row in pairs of values
/// and one left over if it is odd, added to `small`.
fn averaged(
    (above, last): (&[[f32; 2]], &[f32]),
    (below, last_below): (&[[f32; 2]], &[f32]),
    small: &mut Vec<f32>,
) {
    small.extend(above.iter().zip(below).map(|([a, b], [c, d])| (a + b + c + d) * 0.25));
    small.extend(last.iter().zip(last_below).map(|(a, c)| (a + c) * 0.5));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_is_halved_with_the_values_at_its_edges_counted_again() {
        let plane: Vec<f32> = (1..10).map(f32::nearest_from).collect();
        assert_eq!(halved(&plane, 3), [3.0, 4.5, 7.5, 9.0]);
    }
}
