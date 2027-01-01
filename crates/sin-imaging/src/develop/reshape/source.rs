//! Colours read between the pixels of the camera picture.

use sin_cast::{NearestFrom, SaturatingFrom};

use crate::develop::camera::Camera;

/// The pixels of the camera picture that a part is read from, with two
/// more on every side.
pub(super) struct Source {
    pixels: Vec<[f32; 4]>,
    width: usize,
    /// Its corner on the camera picture.
    corner: (f64, f64),
    /// The last column and row of the camera picture.
    last: (f64, f64),
}

impl Source {
    pub(super) fn new<const N: usize>(camera: &Camera<'_>, corners: &[[f64; N]]) -> Self {
        let size = camera.size();
        let last = (f64::from(size.0) - 1.0, f64::from(size.1) - 1.0);
        let points = || corners.iter().flat_map(|corner| corner.as_chunks::<2>().0);
        let (left, right) = reach(points().map(|point| point[0]), last.0);
        let (top, bottom) = reach(points().map(|point| point[1]), last.1);
        let width = usize::saturating_from(right);
        let mut pixels = vec![[0.0; 4]; width * usize::saturating_from(bottom)];
        for (row, y) in pixels.chunks_mut(width).zip(top..) {
            camera.read((left, y), row);
        }
        Self { pixels, width, corner: (f64::nearest_from(left), f64::nearest_from(top)), last }
    }

    /// Green where its place says, and red and blue where theirs do.
    #[inline]
    pub(super) fn apart(&self, [x, y, red_x, red_y, blue_x, blue_y, light]: [f64; 7]) -> [f32; 4] {
        let own = self.at([x, y]);
        let is_here = |there: [f64; 2]| there.map(f64::to_bits) == [x, y].map(f64::to_bits);
        let other = |there| if is_here(there) { own } else { self.at(there) };
        let ([red, ..], [_, green, _, alpha], [_, _, blue, _]) =
            (other([red_x, red_y]), own, other([blue_x, blue_y]));
        brighter([red, green, blue, alpha], light)
    }

    /// The colour at a place, its light multiplied.
    #[inline]
    pub(super) fn lit(&self, [x, y, light]: [f64; 3]) -> [f32; 4] {
        brighter(self.at([x, y]), light)
    }

    /// The colour at a point of the camera picture, in pixels.
    #[expect(clippy::inline_always, reason = "called for every pixel, a third faster in its loop")]
    #[inline(always)]
    pub(super) fn at(&self, [x, y]: [f64; 2]) -> [f32; 4] {
        let (column, across) = parted((x - 0.5).clamp(0.0, self.last.0) - self.corner.0);
        let (row, down) = parted((y - 0.5).clamp(0.0, self.last.1) - self.corner.1);
        let (across, down) = (curve(across), curve(down));
        let start = row.saturating_sub(1) * self.width + column.saturating_sub(1);
        let line = |line: usize| {
            let row = self.pixels.get(start + line * self.width..);
            row.and_then(|row| row.first_chunk::<4>())
                .map_or([0.0; 4], |taps| weighed(taps, across))
        };
        weighed(&[line(0), line(1), line(2), line(3)], down)
    }
}

/// The whole part of a place along a picture, and what is left of it.
#[inline]
fn parted(at: f64) -> (usize, f32) {
    // WHY: turned into a number of 32 bits, which takes the processor a third of the steps
    (usize::saturating_from(u32::saturating_from(at)), f32::nearest_from(at - at.floor()))
}

#[inline]
fn brighter([red, green, blue, alpha]: [f32; 4], light: f64) -> [f32; 4] {
    let light = f32::nearest_from(light);
    [red * light, green * light, blue * light, alpha]
}

/// Four pixels, each `weights` times its colour, added up.
#[inline]
fn weighed([a, b, c, d]: &[[f32; 4]; 4], weights: [f32; 4]) -> [f32; 4] {
    // WHY: spelt out so that the compiler works all four channels at once
    [
        together([a[0], b[0], c[0], d[0]], weights),
        together([a[1], b[1], c[1], d[1]], weights),
        together([a[2], b[2], c[2], d[2]], weights),
        together([a[3], b[3], c[3], d[3]], weights),
    ]
}

#[inline]
fn together([a, b, c, d]: [f32; 4], [first, second, third, fourth]: [f32; 4]) -> f32 {
    d.mul_add(fourth, c.mul_add(third, b.mul_add(second, a * first)))
}

/// How much each of four pixels in a row counts towards a point `t` of the
/// way from the second to the third.
#[inline]
pub(super) fn curve(t: f32) -> [f32; 4] {
    [
        t * t.mul_add(t.mul_add(-0.5, 1.0), -0.5),
        (t * t).mul_add(t.mul_add(1.5, -2.5), 1.0),
        t * t.mul_add(t.mul_add(-1.5, 2.0), 0.5),
        t * t * t.mul_add(0.5, -0.5),
    ]
}

/// The first pixel read along one side and how many, for points between
/// these: two more than they need at either end.
pub(super) fn reach(points: impl Iterator<Item = f64>, last: f64) -> (i64, u32) {
    let (low, high) = points.fold((last, 0.0), |(low, high), at| {
        let at = (at - 0.5).clamp(0.0, last);
        (at.min(low), at.max(high))
    });
    let from = i64::saturating_from(low) - 2;
    (from, u32::saturating_from(i64::saturating_from(high) + 4 - from))
}
