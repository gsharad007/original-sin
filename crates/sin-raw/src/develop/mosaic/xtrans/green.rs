//! Green on an X-Trans sensor, filled in where red or blue was seen.

use rayon::prelude::*;

use super::super::Mosaic;
use super::{EDGE, REPEAT};

/// Green at every place, seen or filled in.
pub(super) struct Green {
    width: usize,
    light: Vec<f32>,
}

impl Green {
    pub(super) fn of(mosaic: &Mosaic) -> Self {
        let places = (0..REPEAT * REPEAT).map(|at| (at % REPEAT, at / REPEAT));
        let greens: Vec<_> = places.map(|place| greens(mosaic, place)).collect();
        let mut light = mosaic.light.clone();
        light.par_chunks_mut(mosaic.width.max(1)).enumerate().for_each(|(y, row)| {
            let greens = greens.iter().skip(y % REPEAT * REPEAT).take(REPEAT);
            greens.enumerate().for_each(|(x, greens)| fill(mosaic, (x, y), (greens.as_ref(), row)));
        });
        Self { width: mosaic.width, light }
    }

    /// Green along row `y`.
    pub(super) fn line(&self, y: usize) -> &[f32] {
        self.light.get(y * self.width..(y + 1) * self.width).unwrap_or_default()
    }

    pub(super) fn at(&self, x: usize, y: usize) -> f32 {
        self.light.get(y * self.width + x).copied().unwrap_or_default()
    }
}

/// Where the greens that one is worked out from lie, across the place and
/// then down it: along the line before it, its own and the one after, the
/// nearest before and after, each as steps through the light and how far
/// off it is.
type Greens = [[[(isize, f32); 2]; 3]; 2];

/// The greens around a place of the filter, unless one is missing.
fn greens(mosaic: &Mosaic, place: (usize, usize)) -> Option<Greens> {
    let mut greens = [[[(0, 0.0); 2]; 3]; 2];
    for (lines, line) in greens.iter_mut().zip([(1, 0), (0, 1)]) {
        for (pair, step) in lines.iter_mut().zip([-1, 0, 1]) {
            let ends = [-1, 1].map(|way| end(mosaic, place, (line, step, way)));
            *pair = [ends[0]?, ends[1]?];
        }
    }
    Some(greens)
}

/// Where the nearest green lies one way along a line so many steps beside a
/// place.
fn end(
    mosaic: &Mosaic,
    (x, y): (usize, usize),
    ((dx, dy), step, way): (Place, isize, isize),
) -> Option<(isize, f32)> {
    let place = (x.cast_signed() + dy * step, y.cast_signed() + dx * step);
    let far = steps_to_green(mosaic, place, (dx * way, dy * way))?;
    let (along, down) = (dy * step + dx * way * far, dx * step + dy * way * far);
    Some((down * mosaic.width.cast_signed() + along, steps(far)))
}

/// Fills in green along a row at each place where the filter is as it is
/// at `x`, unless it is seen there.
fn fill(mosaic: &Mosaic, (x, y): (usize, usize), (greens, row): (Option<&Greens>, &mut [f32])) {
    let is_within = |at: usize, size: usize| at >= 4 && at + 4 < size;
    let greens = greens.filter(|_| is_within(y, mosaic.height));
    let row = if mosaic.colour(x, y) == 1 { &mut [] } else { row };
    for (x, slot) in row.iter_mut().enumerate().skip(x).step_by(REPEAT) {
        let near = greens.filter(|_| is_within(x, mosaic.width));
        *slot = near.map_or_else(|| green(mosaic, (x, y)), |greens| known(mosaic, (x, y), greens));
    }
}

/// Green at `x`, `y`, given where the greens it is worked out from lie.
fn known(mosaic: &Mosaic, (x, y): (usize, usize), greens: &Greens) -> f32 {
    let at = y * mosaic.width + x;
    let light = |&(steps, far): &(isize, f32)| {
        let light = mosaic.light.get(at.wrapping_add_signed(steps));
        (light.copied().unwrap_or_default(), far)
    };
    let pair = |[before, after]: &[_; 2]| Pair { before: light(before), after: light(after) };
    let [level, flat] = greens.each_ref().map(|lines| between(lines.each_ref().map(pair)));
    evened(level, flat)
}

/// Green at `x`, `y` from the greens to both sides and above and below.
fn green(mosaic: &Mosaic, (x, y): (usize, usize)) -> f32 {
    let (x, y) = (x.cast_signed(), y.cast_signed());
    let level = [-1, 0, 1].map(|step| pair(mosaic, (x, y + step), false));
    let flat = [-1, 0, 1].map(|step| pair(mosaic, (x + step, y), true));
    evened(between(level), between(flat))
}

/// Green across a place and down it as one, whichever changes less
/// counting more.
fn evened(level: (f32, f32), flat: (f32, f32)) -> f32 {
    let (across, down) = (weight(level.1), weight(flat.1));
    level.0.mul_add(across, flat.0 * down) / (across + down)
}

/// How much one way counts, by how much green changes along it.
fn weight(change: f32) -> f32 {
    let change = change + EDGE / 8.0;
    1.0 / (change * change)
}

/// Green between the nearest greens on a line, the middle one of three,
/// and how much it changes there and just beside.
fn between([before, own, after]: [Pair; 3]) -> (f32, f32) {
    let beside = f32::midpoint(before.slope(), after.slope());
    (own.middle(), own.slope() + beside)
}

/// The light at a place, or none outside the sensor.
fn seen(mosaic: &Mosaic, (x, y): Place) -> Option<f32> {
    let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
    (x < mosaic.width).then(|| mosaic.light.get(y * mosaic.width + x).copied()).flatten()
}

/// Across, then down, from the sensor's corner or a place on it.
type Place = (isize, isize);

/// The nearest greens before and after a place along a line, and how far
/// off they are.
struct Pair {
    before: (f32, f32),
    after: (f32, f32),
}

impl Pair {
    /// Green at the place, straight between the two.
    fn middle(&self) -> f32 {
        let ((a, near), (b, far)) = (self.before, self.after);
        a.mul_add(far, b * near) / (near + far)
    }

    /// How much green changes each step.
    fn slope(&self) -> f32 {
        (self.after.0 - self.before.0).abs() / (self.before.1 + self.after.1)
    }
}

fn pair(mosaic: &Mosaic, place: Place, upright: bool) -> Pair {
    let seek = |way: isize| nearest(mosaic, place, if upright { (0, way) } else { (way, 0) });
    let (before, after) = (seek(-1), seek(1));
    let only = before.or(after).unwrap_or((0.0, 1.0));
    Pair { before: before.unwrap_or(only), after: after.unwrap_or(only) }
}

/// The nearest green one way along a line, and how far off it is.
fn nearest(mosaic: &Mosaic, (x, y): Place, (dx, dy): Place) -> Option<(f32, f32)> {
    let far = steps_to_green(mosaic, (x, y), (dx, dy))?;
    Some((seen(mosaic, (x + dx * far, y + dy * far))?, steps(far)))
}

/// How far the nearest green is one way along a line.
fn steps_to_green(mosaic: &Mosaic, (x, y): Place, (dx, dy): Place) -> Option<isize> {
    let around = |v: isize| v.rem_euclid(6).unsigned_abs();
    (1..=3).find(|step| mosaic.colour(around(x + dx * step), around(y + dy * step)) == 1)
}

fn steps(far: isize) -> f32 {
    f32::from(i8::try_from(far).unwrap_or(i8::MAX))
}

#[cfg(test)]
mod tests {
    use super::super::super::super::super::filter::{Pattern, tests::XTRANS};
    use super::*;

    #[test]
    fn green_from_places_known_beforehand_is_as_when_they_are_looked_for() {
        let (width, height) = (31, 26);
        let light = (0..width * height)
            .map(|at| steps(isize::try_from(at * 37 % 101).unwrap_or(0)) / 101.0);
        let pattern = Pattern::XTrans(XTRANS);
        let mosaic = Mosaic { width, height, pattern, light: light.collect() };
        let filled = Green::of(&mosaic);
        for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
            let seen = mosaic.colour(x, y) == 1;
            let wanted = if seen { mosaic.line(y)[x] } else { green(&mosaic, (x, y)) };
            assert_eq!(filled.at(x, y), wanted, "{x} {y}");
        }
    }
}
