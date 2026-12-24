//! The missing colours of a Fujifilm X-Trans sensor. More than half its
//! places see green, never more than two away along a row or a column, so
//! green is filled in first, along whichever way it changes less. Red and
//! blue are filled in by how far they are from green nearby, places of
//! about the same green counting most, which keeps edges clean.

use rayon::prelude::*;

use super::super::super::filter::Pattern;
use super::Mosaic;

/// How often the filter repeats.
const REPEAT: usize = 6;
/// How far out red and blue are looked for.
const REACH: isize = 2;
/// The change in light that counts as an edge.
const EDGE: f32 = 0.02;

/// Every pixel's three colours, row by row.
pub(super) fn filled(mosaic: &Mosaic<'_>) -> Vec<f32> {
    let (green, near) = (Green::of(mosaic), near_colours(&mosaic.pattern));
    let filling = &Filling { mosaic, green, near };
    let row = |y: usize| (0..mosaic.width).flat_map(move |x| filling.pixel((x, y)));
    (0..mosaic.height).into_par_iter().flat_map_iter(row).collect()
}

/// Where a colour is found near a place, and how much it counts by how
/// far it is.
type Near = Vec<(isize, isize, f32)>;

/// For each place of the filter, where red and blue lie around it.
fn near_colours(pattern: &Pattern) -> Vec<[Near; 2]> {
    let places = (0..REPEAT * REPEAT).map(|at| (at % REPEAT, at / REPEAT));
    places.map(|place| [0, 2].map(|colour| around(pattern, place, colour))).collect()
}

fn around(pattern: &Pattern, (x, y): (usize, usize), colour: usize) -> Near {
    let steps = (-REACH..=REACH).flat_map(|dy| (-REACH..=REACH).map(move |dx| (dx, dy)));
    let sees = |&(dx, dy): &(isize, isize)| {
        let at = |v: usize, step: isize| (v + REPEAT).saturating_add_signed(step);
        pattern.colour(at(x, dx), at(y, dy)) == colour
    };
    steps.filter(sees).map(|(dx, dy)| (dx, dy, nearness(dx * dx + dy * dy))).collect()
}

/// How much a place counts, by its distance squared: from one beside
/// down to a fifth in the far corners.
fn nearness(squared: isize) -> f32 {
    let squared = f32::from(i16::try_from(squared).unwrap_or(i16::MAX));
    (-squared / 5.0).exp()
}

/// What red and blue are filled in from.
struct Filling<'a> {
    mosaic: &'a Mosaic<'a>,
    green: Green,
    near: Vec<[Near; 2]>,
}

impl Filling<'_> {
    /// The three colours of the pixel at `x`, `y`.
    fn pixel(&self, (x, y): (usize, usize)) -> [f32; 3] {
        let own = self.green.at(x, y);
        let tinted = |near: &Near| own + self.apart(near, (x, y));
        let near = self.near.get(y % REPEAT * REPEAT + x % REPEAT);
        let [red, blue] = near.map_or([own; 2], |near| near.each_ref().map(tinted));
        let light = self.mosaic.light.get(y * self.mosaic.width + x).copied().unwrap_or_default();
        let pixel = match self.mosaic.colour(x, y) {
            0 => [light, own, blue],
            2 => [red, own, light],
            _ => [red, own, blue],
        };
        pixel.map(|v| v.clamp(0.0, 1.0))
    }

    /// How far a colour is from green around `x`, `y`: the places near
    /// that see it averaged, the nearest and those of a like green
    /// counting most.
    fn apart(&self, near: &Near, (x, y): (usize, usize)) -> f32 {
        let own = self.green.at(x, y);
        let seen = near.iter().filter_map(|&(dx, dy, near)| {
            let place = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
            self.apart_at(place, (own, near))
        });
        let (sum, total) = seen.fold((0.0_f32, 0.0_f32), |sum, one| (sum.0 + one.0, sum.1 + one.1));
        if total > 0.0 { sum / total } else { 0.0 }
    }

    /// How far the colour read at a place is from green there, times how
    /// much it counts, and how much that is.
    fn apart_at(&self, (x, y): (usize, usize), (own, near): (f32, f32)) -> Option<(f32, f32)> {
        let place = (x < self.mosaic.width).then_some(y * self.mosaic.width + x)?;
        let (light, green) = (self.mosaic.light.get(place)?, self.green.at(x, y));
        let weight = near * EDGE / (EDGE + (green - own).abs());
        Some((weight * (light - green), weight))
    }
}

/// Green at every place, seen or filled in.
struct Green {
    width: usize,
    light: Vec<f32>,
}

impl Green {
    fn of(mosaic: &Mosaic<'_>) -> Self {
        let row = |y: usize| (0..mosaic.width).map(move |x| green(mosaic, (x, y)));
        let light = (0..mosaic.height).into_par_iter().flat_map_iter(row).collect();
        Self { width: mosaic.width, light }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        self.light.get(y * self.width + x).copied().unwrap_or_default()
    }
}

/// Green at `x`, `y`: as read where the filter lets it through, else from
/// the greens to both sides and above and below, whichever change less
/// counting more.
fn green(mosaic: &Mosaic<'_>, (x, y): (usize, usize)) -> f32 {
    if mosaic.colour(x, y) == 1 {
        return mosaic.light.get(y * mosaic.width + x).copied().unwrap_or_default();
    }
    let (level, flat) = (between(mosaic, (x, y), false), between(mosaic, (x, y), true));
    let (across, down) = (weight(level.1), weight(flat.1));
    level.0.mul_add(across, flat.0 * down) / (across + down)
}

/// How much one way counts, by how much green changes along it.
fn weight(change: f32) -> f32 {
    let change = change + EDGE / 8.0;
    1.0 / (change * change)
}

/// Green at `x`, `y` between the nearest greens in its row (its column
/// when `upright`), and how much it changes there and just beside.
fn between(mosaic: &Mosaic<'_>, (x, y): (usize, usize), upright: bool) -> (f32, f32) {
    let line = |step: isize| {
        let (x, y) = (x.cast_signed(), y.cast_signed());
        pair(mosaic, if upright { (x + step, y) } else { (x, y + step) }, upright)
    };
    let own = line(0);
    let beside = f32::midpoint(line(-1).slope(), line(1).slope());
    (own.middle(), own.slope() + beside)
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

fn pair(mosaic: &Mosaic<'_>, place: Place, upright: bool) -> Pair {
    let seek = |way: isize| nearest(mosaic, place, if upright { (0, way) } else { (way, 0) });
    let (before, after) = (seek(-1), seek(1));
    let only = before.or(after).unwrap_or((0.0, 1.0));
    Pair { before: before.unwrap_or(only), after: after.unwrap_or(only) }
}

/// The nearest green one way along a line, and how far off it is.
fn nearest(mosaic: &Mosaic<'_>, (x, y): Place, (dx, dy): Place) -> Option<(f32, f32)> {
    let step = |step: isize| (step, (x + dx * step, y + dy * step));
    let around = |v: isize| v.rem_euclid(6).unsigned_abs();
    let sees_green = |&(_, (x, y)): &(isize, Place)| mosaic.colour(around(x), around(y)) == 1;
    let (step, (x, y)) = (1..=3).map(step).find(sees_green)?;
    Some((mosaic.seen(x, y)?, f32::from(i8::try_from(step).ok()?)))
}

#[cfg(test)]
mod tests;
