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
    for py in span((cy, radius), pixels.height()) {
        for px in span((cx, radius), pixels.width()) {
            let offset = (f64::from(px) + 0.5 - cx, f64::from(py) + 0.5 - cy);
            let distance = offset.0.hypot(offset.1) / radius;
            if distance < 1.0 {
                touch(&mut pixels.get_pixel_mut(px, py).0, offset, distance);
            }
        }
    }
}

/// The pixels whose middles are within `radius` of a point, along a line of
/// `limit`.
fn span((middle, radius): (f64, f64), limit: u32) -> std::ops::Range<u32> {
    let low = pixel_count((middle - radius).max(0.0) + 1.0) - 1;
    low..pixel_count(middle + radius).min(limit)
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    #[test]
    fn a_line_is_searched_no_further_than_the_circle_or_the_picture() {
        assert_eq!(span((5.0, 2.0), 100), 3..7);
        assert_eq!(span((10.0, 2.0), 100), 8..12);
        assert_eq!(span((5.2, 1.4), 100), 4..7);
        assert_eq!(span((1.0, 3.0), 3), 0..3);
        assert!(span((5.0, 0.4), 100).is_empty(), "between two middles");
    }

    #[test]
    fn only_pixels_whose_middle_is_inside_are_touched() {
        let mut pixels = Deep::new(9, 9);
        let mut found = Vec::new();
        let circle = ((4.5, 3.5), 2.0);
        each_in_circle(&mut pixels, circle, |pixel, offset, away| {
            *pixel = [1; 4];
            found.push((offset, away));
        });
        let touched = pixels.enumerate_pixels().filter(|(_, _, pixel)| pixel.0 == [1; 4]);
        let touched: Vec<(u32, u32)> = touched.map(|(x, y, _)| (x, y)).collect();
        let square: Vec<_> = (2..5).flat_map(|y| (3..6).map(move |x| (x, y))).collect();
        assert_eq!(touched, square, "not those just on the rim");
        assert_eq!((found[1], found[4]), (((0.0, -1.0), 0.5), ((0.0, 0.0), 0.0)));
    }

    #[test]
    fn a_colour_much_redder_than_its_others_is_darkened_to_them() {
        let deep = |level: [u16; 3]| [level[0] * 257, level[1] * 257, level[2] * 257, 99];
        let kept = [[39, 0, 0], [129, 100, 90], [129, 90, 100], [30, 200, 0]];
        for level in kept.map(deep) {
            assert_eq!(without_red(level, 1.0), level);
        }
        let [red, others @ ..] = without_red(deep([40, 0, 0]), 1.0);
        assert_eq!((red, others), (0, [0, 0, 99]));
        let red = |level, weight| without_red(deep(level), weight)[0];
        assert_eq!(red([130, 100, 60], 1.0), 72 * 257);
        assert_eq!(red([130, 100, 60], 0.5), 101 * 257);
    }

    #[test]
    fn a_fix_fades_out_at_its_rim() {
        let mut pixels = Deep::from_pixel(40, 80, Rgba([51_400, 0, 0, 65_535]));
        fix(&mut pixels, Spot::new(0.5, 0.25, 0.25).expect("spot"));
        let red = |x: u32| pixels.get_pixel(x, 20).0[0];
        assert_eq!([red(20), red(26), red(30)], [0, 0, 51_400]);
        // WHY: the middle of this pixel is 0.852 of the radius out, half of the way through the rim
        assert!(red(28).abs_diff(26_054) < 200, "{}", red(28));
    }
}
