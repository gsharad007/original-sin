//! The missing colours of a Bayer sensor, Malvar, He and Cutler's way:
//! each from the neighbours of that colour, corrected by how the pixel's
//! own colour changes there.

use super::{LANES, Mosaic, Planes, Row, mirrored, put, shares};

/// The picture with every pixel's three colours.
pub(super) fn filled(mosaic: Mosaic) -> Planes {
    let (width, height) = (mosaic.width, mosaic.height);
    Planes { width, height, fill: Box::new(move |y, row| mosaic.by_change(y, row)) }
}

/// The ways a colour is found at a pixel: as it was read there; green, by
/// what is around; the colour of the places beside it, and of those above
/// and below; and that of the corners.
type Ways<T> = [T; 5];

impl Mosaic {
    /// Every pixel of row `y`.
    fn by_change(&self, y: usize, row: &mut Row) {
        let near = |step: isize| self.line(mirrored(y.cast_signed() + step, self.height));
        let (lines, taken) = ([-2, -1, 0, 1, 2].map(near), [0, 1, 2].map(|c| self.ways(y, c)));
        let (many, single) = shares(self.width);
        for start in many {
            let found = found(lines, start - 2);
            for (out, taken) in row.iter_mut().zip(taken) {
                let slots = out.iter_mut().skip(start);
                blended(slots, taken.map(|way| found.get(way).unwrap_or(&[0.0; LANES])));
            }
        }
        single.for_each(|x| put(row, x, self.pixel((x, y), taken)));
    }

    /// The colours of the pixel at `x`, `y`, each found the way it is taken.
    fn pixel(&self, (x, y): (usize, usize), taken: [[usize; 2]; 3]) -> [f32; 3] {
        let found = ways(|dx, dy| self.at(x.cast_signed() + dx, y.cast_signed() + dy));
        taken.map(|taken| {
            let way = taken.get(x % 2).and_then(|&way| found.get(way));
            way.copied().unwrap_or_default().clamp(0.0, 1.0)
        })
    }

    /// Which way a colour is found at the even and the odd pixels of a row.
    fn ways(&self, y: usize, colour: usize) -> [usize; 2] {
        [0, 1].map(|x| match self.colour(x, y) {
            own if own == colour => 0,
            1 if self.colour(x + 1, y) == colour => 2,
            1 => 3,
            _ if colour == 1 => 1,
            _ => 4,
        })
    }
}

/// Every way a colour is found, given the light so far across and down.
#[inline]
fn ways(near: impl Fn(isize, isize) -> f32) -> Ways<f32> {
    [near(0, 0), green(&near), along(&near, false), along(&near, true), across(&near)]
}

/// Every way a colour is found at the pixels from the third one after
/// `start` on, given the row they are on and the two either side of it.
#[expect(clippy::indexing_slicing, reason = "each place is within two of one of the lanes")]
fn found(lines: [&[f32]; 5], start: usize) -> Ways<[f32; LANES]> {
    let block = lines.map(|line| {
        let line = line.get(start..).and_then(|rest| rest.first_chunk::<{ LANES + 4 }>());
        line.copied().unwrap_or([0.0; LANES + 4])
    });
    let mut found = [[0.0; LANES]; 5];
    for at in 0..LANES {
        let place = |v: usize, step: isize| (v + 2).wrapping_add_signed(step);
        let ways = ways(|dx, dy| block[place(0, dy)][place(at, dx)]);
        [found[0][at], found[1][at], found[2][at], found[3][at], found[4][at]] = ways;
    }
    found
}

/// Even slots from the first of two lines and odd ones from the second.
fn blended<'a>(slots: impl Iterator<Item = &'a mut f32>, [even, odd]: [&[f32; LANES]; 2]) {
    for (at, (slot, (even, odd))) in slots.zip(even.iter().zip(odd)).enumerate() {
        *slot = if at % 2 == 0 { *even } else { *odd }.clamp(0.0, 1.0);
    }
}

/// Green at a red or blue pixel.
fn green(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let sides = near(0, -1) + near(0, 1) + near(-1, 0) + near(1, 0);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(4.0, sides.mul_add(2.0, -far)) / 8.0
}

/// At a green pixel, the colour beside it in its row, or above and below.
fn along(near: &impl Fn(isize, isize) -> f32, upright: bool) -> f32 {
    let near = |dx: isize, dy: isize| if upright { near(dy, dx) } else { near(dx, dy) };
    let beside = near(-1, 0) + near(1, 0);
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let ends = near(-2, 0) + near(2, 0);
    let tops = near(0, -2) + near(0, 2);
    tops.mul_add(0.5, near(0, 0).mul_add(5.0, beside.mul_add(4.0, -corners - ends))) / 8.0
}

/// At a red pixel, blue, or at a blue one, red: from the corners.
fn across(near: &impl Fn(isize, isize) -> f32) -> f32 {
    let corners = near(-1, -1) + near(1, -1) + near(-1, 1) + near(1, 1);
    let far = near(0, -2) + near(0, 2) + near(-2, 0) + near(2, 0);
    near(0, 0).mul_add(6.0, corners.mul_add(2.0, -1.5 * far)) / 8.0
}
