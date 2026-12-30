//! Red-eye: the red taken out of the pupils inside a spot.

use sin_cast::{NearestFrom, pixel_count};
use sin_catalog::develop::Spot;

use super::{Deep, Level};

/// Takes the red out of the pupils inside one spot, fading out at its rim.
pub(super) fn fix(pixels: &mut Deep, spot: Spot) {
    let (width, height) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let [x, y, radius] = spot.parts();
    let (cx, cy, radius) = (x * width, y * height, radius * width.min(height));
    each_in_circle(pixels, ((cx, cy), radius), |pixel, _, distance| {
        *pixel = without_red(*pixel, f32::nearest_from((1.0 - distance) / 0.3).min(1.0));
    });
}

fn without_red([r, g, b, a]: [u16; 4], weight: f32) -> [u16; 4] {
    let (red, green, blue) = (r.level(), g.level(), b.level());
    if red < 40.0 || red < 1.3 * green.max(blue) {
        return [r, g, b, a];
    }
    let dark = f32::midpoint(green, blue) * 0.9;
    [u16::of((dark - red).mul_add(weight, red)), g, b, a]
}

/// Hands `touch` each pixel whose middle is inside the circle, with its
/// offset from the centre in pixels and its distance as a share of the
/// radius.
pub(super) fn each_in_circle(
    pixels: &mut Deep,
    ((cx, cy), radius): ((f64, f64), f64),
    mut touch: impl FnMut(&mut [u16; 4], (f64, f64), f64),
) {
    let span = |middle: f64, limit: u32| {
        let low = pixel_count((middle - radius).max(0.0) + 1.0) - 1;
        low..pixel_count(middle + radius + 1.0).min(limit)
    };
    for py in span(cy, pixels.height()) {
        for px in span(cx, pixels.width()) {
            let offset = (f64::from(px) + 0.5 - cx, f64::from(py) + 0.5 - cy);
            let distance = offset.0.hypot(offset.1) / radius;
            if distance < 1.0 {
                touch(&mut pixels.get_pixel_mut(px, py).0, offset, distance);
            }
        }
    }
}
