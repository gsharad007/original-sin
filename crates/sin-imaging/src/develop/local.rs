//! Local adjustments, drawn on the developed picture after tone and colour
//! and before the effects: each pixel is lightened, saturated or warmed by
//! how far inside each area it lies.

use sin_cast::NearestFrom;
use sin_catalog::develop::{Area, Develop, Local};

use super::chain::Tool;
use super::detail::brightness;
use super::effects::{distance, smoothstep};
use super::tile::{Tile, held};
use crate::channels::each;

/// Every local adjustment of a recipe, in one pass over the picture.
pub(super) struct Areas<'a>(&'a Develop);

impl<'a> Areas<'a> {
    pub(super) const fn new(recipe: &'a Develop) -> Option<Self> {
        if recipe.local.is_empty() { None } else { Some(Self(recipe)) }
    }
}

impl Tool for Areas<'_> {
    fn work(&self, tile: &mut Tile) {
        let size = (f64::from(tile.whole.0), f64::from(tile.whole.1));
        let placed = |local: &Local| (Placed::new(self.0, local.area, size), *local);
        let placed: Vec<(Placed, Local)> = self.0.local.iter().map(placed).collect();
        tile.each(|place, rgb| {
            let areas = placed.iter().map(|(area, local)| (area.weight(place), local));
            let felt = areas.filter(|(weight, _)| *weight != 0.0);
            each(felt.fold(rgb, |rgb, (weight, local)| adjusted(rgb, local, weight)), held)
        });
    }
}

/// One area placed on the picture, in pixels.
enum Placed {
    Radial { centre: (f32, f32), radius: f32, outside: bool },
    Graduated { from: (f32, f32), step: (f32, f32) },
}

impl Placed {
    fn new(recipe: &Develop, area: Area, size: (f64, f64)) -> Self {
        match area {
            Area::Radial { spot, outside } => {
                let [x, y, radius] = recipe.placed_circle(spot, size).map(f32::nearest_from);
                Self::Radial { centre: (x, y), radius: radius.max(1.0), outside }
            }
            Area::Graduated { from, to } => {
                let camera = recipe.camera_shape(size.0, size.1);
                let place = |point: [f64; 2]| {
                    let (u, v) = recipe.place_point(point.into(), camera);
                    (f32::nearest_from(u * size.0), f32::nearest_from(v * size.1))
                };
                let (from, to) = (place(from.parts()), place(to.parts()));
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let length = distance(from, to).max(1.0);
                Self::Graduated { from, step: (dx / length / length, dy / length / length) }
            }
        }
    }

    /// How strongly the adjustment works at a point: 1 fully, 0 not at all.
    fn weight(&self, (x, y): (f32, f32)) -> f32 {
        match *self {
            Self::Radial { centre, radius, outside } => {
                let inside = 1.0 - smoothstep(0.5, 1.0, distance((x, y), centre) / radius);
                if outside { 1.0 - inside } else { inside }
            }
            Self::Graduated { from, step } => {
                let along = (x - from.0).mul_add(step.0, (y - from.1) * step.1);
                1.0 - smoothstep(0.0, 1.0, along)
            }
        }
    }
}

/// Exposure in stops as the global slider has them, then saturation, then
/// warmth, each scaled by `weight`.
fn adjusted(rgb: [f32; 3], local: &Local, weight: f32) -> [f32; 3] {
    let gain = (f32::from(local.exposure) / 66.0 * weight).exp2();
    let lit = each(rgb, |value| (value * gain).min(255.0));
    let grey = brightness(lit);
    let keep = (f32::from(local.saturation) / 100.0).mul_add(weight, 1.0);
    let warm = f32::from(local.warmth) * 0.3 * weight;
    let [r, g, b] = each(lit, |value| (value - grey).mul_add(keep, grey));
    [r + warm, g, b - warm]
}

#[cfg(test)]
mod tests;
