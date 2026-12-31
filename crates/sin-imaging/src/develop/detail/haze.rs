//! Dehazing, after He, Sun and Tang's dark channel (2009): haze lifts the
//! darkest colour of every patch towards the light of the sky, so taking
//! that back clears it. Each pixel goes by the haziest patch it lies in,
//! so that a near object leaves no veil round it.

use sin_cast::{NearestFrom, SaturatingFrom};

use super::{FULL, Field, Window, brightness, least_around, lights, most_around};
use crate::channels::{each, paired};
use crate::develop::chain::Tool;
use crate::develop::tile::{Tile, held};

/// How much of the haze is taken away at the strongest, and the least
/// light let through, so that the far distance does not turn to noise.
const MOST: f32 = 0.95;
const LEAST_THROUGH: f32 = 0.1;
/// The patch the darkest colour is taken over, as a share of the picture's
/// longest side.
const PATCH: usize = 36;
/// The variance of brightness below which a part counts as flat.
const FLAT: f32 = 1e-3 * FULL * FULL;

/// Haze taken away or laid on.
pub(in crate::develop) struct Haze {
    /// The light of the sky.
    sky: [f32; 3],
    kind: Kind,
}

enum Kind {
    /// Taken away: how much light comes through it, as it follows the
    /// picture's brightness.
    Cleared(Field<2>),
    /// Laid on, as thick as this.
    Laid(f32),
}

impl Haze {
    /// Haze taken away by `amount` above nought, or added below, from -100
    /// to 100, from the picture `small` is a copy of.
    pub(in crate::develop) fn new(amount: i8, small: &Tile) -> Option<Self> {
        let measured = Measured { small, width: small.width() };
        let strength = f32::from(amount.unsigned_abs().min(100)) / 100.0;
        match amount {
            0 => None,
            ..0 => Some(Self { sky: measured.sky(), kind: Kind::Laid(strength * 0.5) }),
            _ => {
                let sky = measured.sky();
                Some(Self { sky, kind: Kind::Cleared(measured.through(sky, MOST * strength)) })
            }
        }
    }
}

impl Tool for Haze {
    fn work(&self, tile: &mut Tile) {
        let sky = self.sky;
        match &self.kind {
            Kind::Laid(thick) => {
                let laid = |light: f32, sky: f32| (sky - light).mul_add(*thick, light);
                tile.each(|_, rgb| paired(rgb, sky, laid));
            }
            Kind::Cleared(through) => through.over(tile, |_, rgb, [slope, more]| {
                let through = 1.0 / slope.mul_add(brightness(rgb), more).max(LEAST_THROUGH);
                let clear = |light: f32, sky: f32| (light - sky).mul_add(through, sky);
                each(paired(rgb, sky, clear), held)
            }),
        }
    }
}

/// A small copy whose haze is measured.
struct Measured<'a> {
    small: &'a Tile,
    width: usize,
}

impl Measured<'_> {
    /// The light of the sky: the average colour of the haziest thousandth,
    /// where the darkest colour round it is lightest.
    fn sky(&self) -> [f32; 3] {
        let mut order: Vec<(usize, f32)> = self.darkest([1.0; 3]).into_iter().enumerate().collect();
        let count = (order.len() / 1000).max(1);
        if count < order.len() {
            order.select_nth_unstable_by(count, |a, b| b.1.total_cmp(&a.1));
        }
        self.small.rgb.each_ref().map(|plane| {
            let haziest = order.iter().take(count).filter_map(|&(at, _)| plane.get(at));
            haziest.sum::<f32>() / f32::nearest_from(count)
        })
    }

    /// How much light comes through the haze: from the darkest colour of
    /// the haziest patch round each pixel, each colour over the sky's,
    /// following the brightness.
    fn through(&self, sky: [f32; 3], strength: f32) -> Field<2> {
        let darkest = self.darkest(sky.map(|sky| 1.0 / sky.max(f32::EPSILON)));
        let hazy = most_around(&darkest, self.width, self.patch());
        let through: Vec<f32> = hazy.iter().map(|dark| strength.mul_add(-dark, 1.0)).collect();
        let window = Window { width: self.width, radius: (self.longest() / 100).max(2) };
        Field::new(window.guide(&lights(self.small)).lines(&through, FLAT), self.width)
    }

    /// The darkest colour in the patch round each pixel, each colour
    /// `scale` times its level.
    fn darkest(&self, scale: [f32; 3]) -> Vec<f32> {
        let [red, green, blue] = &self.small.rgb;
        let own = red.iter().zip(green).zip(blue).map(|((&red, &green), &blue)| {
            let [red, green, blue] =
                paired([red, green, blue], scale, |level, scale| level * scale);
            red.min(green).min(blue)
        });
        least_around(&own.collect::<Vec<f32>>(), self.width, self.patch())
    }

    /// How far a patch reaches either side of its middle.
    fn patch(&self) -> usize {
        (self.longest() / PATCH).max(1)
    }

    fn longest(&self) -> usize {
        let (width, height) = self.small.part.size;
        usize::saturating_from(width.max(height))
    }
}
