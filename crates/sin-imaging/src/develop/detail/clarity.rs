//! Clarity: the contrast of the middle-sized detail, the picture less a
//! smooth copy of itself, raised most in the middle tones.

use super::{FULL, Field, Window, brightness, lights};
use crate::channels::each;
use crate::develop::chain::Tool;
use crate::develop::tile::{Tile, held};

/// The variance of brightness below which a part counts as flat.
const FLAT: f32 = 0.01 * FULL * FULL;

/// The contrast of the middle-sized detail changed.
pub(in crate::develop) struct Clarity {
    strength: f32,
    /// How the smooth copy follows the picture's brightness.
    base: Field<2>,
}

impl Clarity {
    /// Contrast raised by `amount` above nought, lowered below, from -100
    /// to 100, for the picture `small` is a copy of.
    pub(in crate::develop) fn new(amount: i8, small: &Tile) -> Option<Self> {
        if amount == 0 {
            return None;
        }
        let (light, width) = (lights(small), small.width());
        let radius = (width.max(light.len() / width.max(1)) / 60).max(2);
        let base = Window { width, radius }.guide(&light).own_lines(FLAT);
        let strength = f32::from(amount.clamp(-100, 100)) / 100.0;
        Some(Self { strength, base: Field::new(base, width) })
    }
}

impl Tool for Clarity {
    fn work(&self, tile: &mut Tile) {
        self.base.over(tile, |_, rgb, [slope, more]| {
            let light = brightness(rgb);
            let detail = slope.mul_add(-light, light) - more;
            let share = light / FULL;
            // WHY: most in the middle tones, so that the ends do not clip
            let lift = self.strength * detail * 4.0 * share * (1.0 - share);
            each(rgb, |value| held(value + lift))
        });
    }
}
