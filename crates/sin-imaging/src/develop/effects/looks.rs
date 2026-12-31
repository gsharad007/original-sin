//! The colour looks and the vignette.

use sin_cast::NearestFrom;
use sin_catalog::develop::{Develop, Spot, Tint, hue_colour};

use super::{distance, extent, from_middle, smoothstep};
use crate::channels::{each, paired};
use crate::develop::chain::Tool;
use crate::develop::detail::LUMA;
use crate::develop::tile::Tile;

/// Black and white through a coloured filter.
pub(in crate::develop) struct Filter([f32; 3]);

impl Filter {
    /// The filter of this hue: how much each colour counts towards the
    /// grey behind it.
    pub(in crate::develop) fn new(hue: Option<u16>) -> Option<Self> {
        let colour = each(hue_colour(hue?), f32::nearest_from);
        let weights = paired(LUMA, colour, |weight, colour| weight * (0.15 + colour));
        let total: f32 = weights.iter().sum();
        Some(Self(each(weights, |weight| weight / total)))
    }
}

impl Tool for Filter {
    fn work(&self, tile: &mut Tile) {
        tile.each(|_, rgb| [grey(rgb, self.0); 3]);
    }
}

fn grey([red, green, blue]: [f32; 3], [first, second, third]: [f32; 3]) -> f32 {
    third.mul_add(blue, first.mul_add(red, second * green))
}

/// The picture washed in one colour.
pub(in crate::develop) struct Wash {
    /// The colour, softened to a middle tone.
    colour: [f32; 3],
    strength: f32,
}

impl Wash {
    pub(in crate::develop) fn new(tint: Option<Tint>) -> Option<Self> {
        let tint = tint?;
        let soft = |level: f64| 0.5f32.mul_add(f32::nearest_from(level), 0.25);
        let strength = f32::from(tint.strength()) / 100.0;
        Some(Self { colour: each(hue_colour(tint.hue()), soft), strength })
    }
}

impl Tool for Wash {
    fn work(&self, tile: &mut Tile) {
        tile.each(|_, rgb| {
            let light = grey(rgb, LUMA) / 255.0;
            let wash = each(self.colour, |colour| washed(light, colour) * 255.0);
            paired(rgb, wash, |level, wash| (wash - level).mul_add(self.strength, level))
        });
    }
}

/// A grey of `light`, from 0 to 1, washed in a colour: black stays black,
/// white stays white, and the middle takes the colour.
fn washed(light: f32, colour: f32) -> f32 {
    match light {
        ..0.5 => 2.0 * light * colour,
        _ => (2.0 * (1.0 - light)).mul_add(colour - 1.0, 1.0),
    }
}

/// Colour kept inside a circle, and grey outside it.
pub(in crate::develop) struct Focal<'a> {
    recipe: &'a Develop,
    spot: Spot,
}

impl<'a> Focal<'a> {
    pub(in crate::develop) fn new(recipe: &'a Develop) -> Option<Self> {
        Some(Self { recipe, spot: recipe.effects.focal? })
    }
}

/// A colour taken this far towards its grey, from 0 to 1.
fn greyed(rgb: [f32; 3], share: f32) -> [f32; 3] {
    paired(rgb, [grey(rgb, LUMA); 3], |level, grey| (grey - level).mul_add(share, level))
}

impl Tool for Focal<'_> {
    fn work(&self, tile: &mut Tile) {
        let size = (f64::from(tile.whole.0), f64::from(tile.whole.1));
        let [x, y, radius] = each(self.recipe.placed_circle(self.spot, size), f32::nearest_from);
        if radius <= 0.0 {
            return;
        }
        let away = |place| smoothstep(0.8 * radius, 1.2 * radius, distance(place, (x, y)));
        tile.each(|place, rgb| greyed(rgb, away(place)));
    }
}

/// The corners darkened or lightened.
pub(in crate::develop) struct Vignette {
    /// The level the corners go towards, and how far.
    towards: f32,
    strength: f32,
}

impl Vignette {
    /// Darkened by `amount` below nought, lightened above, from -100 to
    /// 100.
    pub(in crate::develop) fn new(amount: i8) -> Option<Self> {
        let towards = match amount {
            0 => return None,
            ..0 => 0.0,
            _ => 255.0,
        };
        Some(Self { towards, strength: f32::from(amount).abs() / 100.0 * 0.85 })
    }
}

impl Tool for Vignette {
    fn work(&self, tile: &mut Tile) {
        let size = extent(tile.whole);
        tile.each(|place, rgb| {
            let fall = self.strength * smoothstep(0.35, 1.0, from_middle(place, size));
            each(rgb, |level| (self.towards - level).mul_add(fall, level))
        });
    }
}
