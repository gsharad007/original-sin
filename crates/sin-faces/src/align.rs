//! A face cut out and turned upright, the way the recogniser was trained:
//! the eyes, nose and mouth moved onto fixed places in a small square.

use image::{Rgb, RgbImage};
use sin_cast::{NearestFrom, SaturatingFrom};

/// The side of the square the recogniser looks at.
pub(crate) const SIDE: u32 = 112;

/// Where the five marks go in the square: the standard template the
/// recogniser was trained with.
const TEMPLATE: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

/// The face whose marks are given, cut from the picture: scaled, turned and
/// moved so its marks fall as near the template's as they can.
#[must_use]
pub fn aligned(picture: &RgbImage, marks: &[[f32; 2]; 5]) -> RgbImage {
    let fit = Similarity::fitted(marks, &TEMPLATE);
    RgbImage::from_fn(SIDE, SIDE, |x, y| {
        let [sx, sy] = fit.back([pixel(x), pixel(y)]);
        sample(picture, sx, sy)
    })
}

fn pixel(at: u32) -> f32 {
    f32::nearest_from(at)
}

/// Scale, turn and move, without mirroring: `[a -b; b a] p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Similarity {
    a: f32,
    b: f32,
    t: [f32; 2],
}

impl Similarity {
    /// The one that carries `from` closest to `to`, by least squares.
    fn fitted(from: &[[f32; 2]; 5], to: &[[f32; 2]; 5]) -> Self {
        let mean = |points: &[[f32; 2]; 5]| {
            let [x, y] = points.iter().fold([0.0, 0.0], |[x, y], p| [x + p[0], y + p[1]]);
            [x / 5.0, y / 5.0]
        };
        let (mf, mt) = (mean(from), mean(to));
        let (mut dot, mut cross, mut spread) = (0.0_f32, 0.0_f32, 0.0_f32);
        for (p, q) in from.iter().zip(to) {
            let (px, py) = (p[0] - mf[0], p[1] - mf[1]);
            let (qx, qy) = (q[0] - mt[0], q[1] - mt[1]);
            dot += px.mul_add(qx, py * qy);
            cross += px.mul_add(qy, -(py * qx));
            spread += px.mul_add(px, py * py);
        }
        let (a, b) =
            if spread > f32::EPSILON { (dot / spread, cross / spread) } else { (1.0, 0.0) };
        let t = [mt[0] - a.mul_add(mf[0], -(b * mf[1])), mt[1] - b.mul_add(mf[0], a * mf[1])];
        Self { a, b, t }
    }

    #[cfg(test)]
    fn forward(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.a.mul_add(x, -(self.b * y)) + self.t[0], self.b.mul_add(x, self.a * y) + self.t[1]]
    }

    /// Where a point of the square came from in the picture.
    fn back(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (x, y) = (x - self.t[0], y - self.t[1]);
        let size = self.a.mul_add(self.a, self.b * self.b).max(f32::EPSILON);
        [self.a.mul_add(x, self.b * y) / size, self.a.mul_add(y, -(self.b * x)) / size]
    }
}

/// The colour between pixels, blended from the four around it; black
/// outside the picture.
pub(crate) fn sample(picture: &RgbImage, x: f32, y: f32) -> Rgb<u8> {
    let (left, top) = (x.floor(), y.floor());
    let (fx, fy) = (x - left, y - top);
    let (left, top) = (i64::saturating_from(left), i64::saturating_from(top));
    let at = |dx: i64, dy: i64| pixel_or_black(picture, left + dx, top + dy);
    let (upper, lower) = (mixed(at(0, 0), at(1, 0), fx), mixed(at(0, 1), at(1, 1), fx));
    Rgb(mixed(upper, lower, fy).map(|value| u8::saturating_from(value.round().clamp(0.0, 255.0))))
}

/// The pixel at `x`, `y` as numbers; black outside the picture.
fn pixel_or_black(picture: &RgbImage, x: i64, y: i64) -> [f32; 3] {
    let inside =
        x >= 0 && y >= 0 && x < i64::from(picture.width()) && y < i64::from(picture.height());
    if inside {
        picture.get_pixel(u32::saturating_from(x), u32::saturating_from(y)).0.map(f32::from)
    } else {
        [0.0; 3]
    }
}

/// Each of `from` moved `share` of the way to `to`.
fn mixed(mut from: [f32; 3], to: [f32; 3], share: f32) -> [f32; 3] {
    from.iter_mut().zip(to).for_each(|(value, end)| *value = (end - *value).mul_add(share, *value));
    from
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn the_template_maps_to_itself_and_a_scaled_copy_back_to_it() {
        let same = Similarity::fitted(&TEMPLATE, &TEMPLATE);
        assert!(close([same.a, same.b], [1.0, 0.0]) && close(same.t, [0.0, 0.0]), "{same:?}");
        let bigger = TEMPLATE.map(|[x, y]| [x.mul_add(2.0, 30.0), y.mul_add(2.0, 10.0)]);
        let fit = Similarity::fitted(&bigger, &TEMPLATE);
        for (from, to) in bigger.iter().zip(&TEMPLATE) {
            assert!(close(fit.forward(*from), *to));
            assert!(close(fit.back(*to), *from));
        }
    }

    #[test]
    fn a_tilted_face_is_turned_upright() {
        let turn = Similarity { a: 0.0, b: 1.0, t: [200.0, 0.0] };
        let tilted = TEMPLATE.map(|point| turn.forward(point));
        let fit = Similarity::fitted(&tilted, &TEMPLATE);
        assert!(close([fit.a, fit.b], [0.0, -1.0]), "a quarter turn back: {fit:?}");
        let blank = Similarity::fitted(&[[5.0, 5.0]; 5], &TEMPLATE);
        assert!(close([blank.a, blank.b], [1.0, 0.0]), "no spread, no scaling");
    }

    #[test]
    fn the_cut_takes_the_pixels_under_the_template() {
        let mut picture = RgbImage::from_pixel(300, 300, Rgb([0, 0, 255]));
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            if x < 150 && y < 150 {
                *pixel = Rgb([255, 0, 0]);
            }
        }
        let marks = TEMPLATE.map(|[x, y]| [x + 94.0, y + 94.0]);
        let face = aligned(&picture, &marks);
        assert_eq!(face.dimensions(), (SIDE, SIDE));
        assert_eq!(face.get_pixel(10, 10), &Rgb([255, 0, 0]));
        assert_eq!(face.get_pixel(100, 100), &Rgb([0, 0, 255]));
        let outside = aligned(&picture, &TEMPLATE.map(|[x, y]| [x - 500.0, y]));
        assert_eq!(outside.get_pixel(5, 5), &Rgb([0, 0, 0]), "black beyond the edge");
    }
}
