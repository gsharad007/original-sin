//! Local adjustments, drawn on the developed picture after tone and colour
//! and before the effects: each pixel is lightened, saturated or warmed by
//! how far inside each area it lies.

use image::RgbaImage;
use sin_catalog::develop::{Area, Develop, Local};

use super::byte;
use super::effects::{each, smoothstep};

/// How much red, green and blue count towards a grey.
const LUMA: [f64; 3] = [0.299, 0.587, 0.114];

/// One area placed on the picture, in pixels.
enum Placed {
    Radial { centre: (f64, f64), radius: f64, outside: bool },
    Graduated { from: (f64, f64), step: (f64, f64) },
}

impl Placed {
    fn new(recipe: &Develop, area: Area, size: (f64, f64)) -> Self {
        match area {
            Area::Radial { spot, outside } => {
                let [x, y, radius] = recipe.placed_circle(spot, size);
                Self::Radial { centre: (x, y), radius: radius.max(1.0), outside }
            }
            Area::Graduated { from, to } => {
                let camera = recipe.camera_shape(size.0, size.1);
                let place = |point: [f64; 2]| {
                    let (u, v) = recipe.place_point(point.into(), camera);
                    (u * size.0, v * size.1)
                };
                let (from, to) = (place(from.parts()), place(to.parts()));
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let length = dx.hypot(dy).max(1.0);
                Self::Graduated { from, step: (dx / length / length, dy / length / length) }
            }
        }
    }

    /// How strongly the adjustment works at a point: 1 fully, 0 not at all.
    fn weight(&self, (x, y): (f64, f64)) -> f64 {
        match *self {
            Self::Radial { centre, radius, outside } => {
                let inside =
                    1.0 - smoothstep(0.5, 1.0, (x - centre.0).hypot(y - centre.1) / radius);
                if outside { 1.0 - inside } else { inside }
            }
            Self::Graduated { from, step } => {
                let along = (x - from.0).mul_add(step.0, (y - from.1) * step.1);
                1.0 - smoothstep(0.0, 1.0, along)
            }
        }
    }
}

/// Every local adjustment, in one pass over the picture.
pub(super) fn apply(pixels: &mut RgbaImage, recipe: &Develop) {
    if recipe.local.is_empty() || pixels.width() == 0 || pixels.height() == 0 {
        return;
    }
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let placed: Vec<(Placed, Local)> =
        recipe.local.iter().map(|local| (Placed::new(recipe, local.area, size), *local)).collect();
    each(pixels, |x, y, pixel| {
        let mut rgb = [pixel[0], pixel[1], pixel[2]].map(f64::from);
        for (area, local) in &placed {
            let weight = area.weight((x, y));
            if weight > 0.0 {
                rgb = adjusted(rgb, local, weight);
            }
        }
        for (slot, value) in pixel[..3].iter_mut().zip(rgb) {
            *slot = byte(value);
        }
    });
}

/// Exposure in stops as the global slider has them, then saturation, then
/// warmth, each scaled by `weight`.
fn adjusted(rgb: [f64; 3], local: &Local, weight: f64) -> [f64; 3] {
    let gain = (f64::from(local.exposure) / 66.0 * weight).exp2();
    let lit = rgb.map(|value| (value * gain).min(255.0));
    let grey: f64 = lit.iter().zip(LUMA).map(|(value, share)| value * share).sum();
    let keep = (f64::from(local.saturation) / 100.0).mul_add(weight, 1.0);
    let warm = f64::from(local.warmth) * 0.3 * weight;
    let [r, g, b] = lit.map(|value| (value - grey).mul_add(keep, grey));
    [r + warm, g, b - warm]
}

#[cfg(test)]
mod tests;
