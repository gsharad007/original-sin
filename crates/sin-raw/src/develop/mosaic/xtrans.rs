//! The missing colours of a Fujifilm X-Trans sensor. More than half its
//! places see green, never more than two away along a row or a column, so
//! green is filled in first, along whichever way it changes less. Red and
//! blue are filled in by how far they are from green nearby, places of
//! about the same green counting most, which keeps edges clean.

use super::super::super::filter::Pattern;
use super::{LANES, Mosaic, Planes, Row, put, shares};

mod green;
mod lanes;
use green::Green;
use lanes::{Block, lanes};

/// How often the filter repeats.
const REPEAT: usize = 6;
/// How far out red and blue are looked for.
const REACH: isize = 2;
/// How many places that is, from one side to the other.
const ACROSS: usize = 5;
/// The change in light that counts as an edge.
const EDGE: f32 = 0.02;

/// The picture with every pixel's three colours.
pub(super) fn filled(mosaic: Mosaic) -> Planes {
    let (width, height) = (mosaic.width, mosaic.height);
    let (green, near) = (Green::of(&mosaic), near_colours(&mosaic.pattern));
    let sees = [0, 2].map(|colour| {
        let seen = [0, 1, 2].map(|own| f32::from(u8::from(own == colour)));
        mosaic.pattern.spread(seen, width)
    });
    let filling = Filling { mosaic, green, near, sees };
    Planes { width, height, fill: Box::new(move |y, row| filling.fill(y, row)) }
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

/// How much each place counts, row by row from the far corner.
fn all_nearness() -> [[f32; ACROSS]; ACROSS] {
    // WHY: how far off a place is, whichever way
    let steps = [REACH, 1, 0, 1, REACH];
    steps.map(|dy| steps.map(|dx| nearness(dx * dx + dy * dy)))
}

/// What red and blue are filled in from.
struct Filling {
    mosaic: Mosaic,
    green: Green,
    near: Vec<[Near; 2]>,
    /// Along each row until the filter repeats, one where red is seen and
    /// nought elsewhere, then the same for blue.
    sees: [Vec<Vec<f32>>; 2],
}

/// One row of the sensor: its light, green, and where red and blue are
/// seen on it. All are empty for a row past its edges.
type Line<'a> = [&'a [f32]; 4];

impl Filling {
    /// Every pixel of row `y`: many at once, but one by one at the ends,
    /// where some of what is around them is off the sensor.
    fn fill(&self, y: usize, row: &mut Row) {
        let lines = [0, 1, 2, 3, 4].map(|down| (y + down).checked_sub(2).map(|y| self.line(y)));
        let (lines, nearness) = (lines.map(Option::unwrap_or_default), all_nearness());
        let (many, single) = shares(self.mosaic.width);
        for start in many {
            let pixels = lanes(&lines.map(|line| block(line, start - 2)), &nearness);
            for (out, light) in row.iter_mut().zip(pixels) {
                out.iter_mut().skip(start).zip(light).for_each(|(slot, light)| *slot = light);
            }
        }
        single.for_each(|x| put(row, x, self.pixel((x, y))));
    }

    /// The row this far down the sensor.
    fn line(&self, y: usize) -> Line<'_> {
        let light = self.mosaic.line(y);
        let sees = self.sees.each_ref().map(|rows| {
            let row = rows.get(y % REPEAT).filter(|_| !light.is_empty());
            row.map_or_else(<&[f32]>::default, Vec::as_slice)
        });
        [light, self.green.line(y), sees[0], sees[1]]
    }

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

/// Some places of a line from `start` on, noughts where it has none.
fn block(line: Line<'_>, start: usize) -> Block {
    line.map(|values| {
        let values = values.get(start..).and_then(|rest| rest.first_chunk());
        values.copied().unwrap_or([0.0; LANES + 4])
    })
}

#[cfg(test)]
mod tests;
