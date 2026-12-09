//! Healing and cloning, drawn on the camera picture before straightening
//! and the crop. A clone copies another part as it is. A heal copies its
//! texture and then shifts it, smoothly across the patch, by how the light
//! and colour just around the spot differ from those around the part
//! copied, so the edge disappears.

use image::{RgbaImage, imageops};
use sin_catalog::develop::{Mend, Patch};

use super::effects::smoothstep;
use super::{bilinear, byte, whole};

/// Places round a circle where light and colour are compared.
const AROUND: usize = 24;
/// The part of the radius that is covered fully; the rest fades out.
const SOLID: f64 = 0.7;

/// Covers one patch's spot.
pub(super) fn mend(pixels: &mut RgbaImage, patch: Patch) {
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let [x, y, radius] = patch.spot.parts();
    let (centre, radius) = ((x * size.0, y * size.1), radius * size.0.min(size.1));
    if radius < 1.0 {
        return;
    }
    let source = patch.from.map_or_else(
        || best_source(pixels, centre, radius),
        |from| {
            let [fx, fy] = from.parts();
            (fx * size.0, fy * size.1)
        },
    );
    let taken = Taken::new(pixels, source, radius * 1.3);
    let shift = (patch.mend == Mend::Heal).then(|| Ring::new(pixels, &taken, centre, radius));
    cover(pixels, (centre, radius), &taken, shift.as_ref());
}

/// A copy of the part a patch takes from, so that covering one spot
/// never reads what was just covered.
struct Taken {
    pixels: RgbaImage,
    /// Where the copy's middle, the source's centre, falls on it.
    middle: (f64, f64),
}

impl Taken {
    fn new(pixels: &RgbaImage, (x, y): (f64, f64), reach: f64) -> Self {
        let edge = |middle: f64, limit: u32| {
            let low = whole((middle - reach - 2.0).max(0.0) + 1.0) - 1;
            (low.min(limit - 1), whole(middle + reach + 3.0).min(limit))
        };
        let (left, right) = edge(x, pixels.width());
        let (top, bottom) = edge(y, pixels.height());
        let (width, height) = ((right - left).max(1), (bottom - top).max(1));
        let copy = imageops::crop_imm(pixels, left, top, width, height).to_image();
        Self { pixels: copy, middle: (x - f64::from(left), y - f64::from(top)) }
    }

    /// The colour at an offset from the source's centre, in pixels.
    fn at(&self, (dx, dy): (f64, f64)) -> [f64; 3] {
        let [r, g, b, _] =
            bilinear(&self.pixels, self.middle.0 + dx - 0.5, self.middle.1 + dy - 0.5);
        [r, g, b].map(f64::from)
    }
}

/// The colour of the picture at a point, in pixels.
fn sample(pixels: &RgbaImage, at: (f64, f64)) -> [f64; 3] {
    let [red, green, blue, _] = bilinear(pixels, at.0 - 0.5, at.1 - 0.5);
    [red, green, blue].map(f64::from)
}

/// The places round a circle of `radius` pixels, as offsets from its
/// centre.
fn around(radius: f64) -> impl Iterator<Item = (f64, f64)> {
    (0..AROUND).map(move |k| {
        let turn = std::f64::consts::TAU * f64::from(u32::try_from(k).unwrap_or(0));
        let (sin, cos) = (turn / f64::from(u32::try_from(AROUND).unwrap_or(1))).sin_cos();
        (cos * radius, sin * radius)
    })
}

/// How the light and colour just outside the spot differ from those just
/// outside the part copied, at each place round the rim.
struct Ring {
    places: Vec<(f64, f64)>,
    differences: Vec<[f64; 3]>,
}

impl Ring {
    fn new(pixels: &RgbaImage, taken: &Taken, (cx, cy): (f64, f64), radius: f64) -> Self {
        let places: Vec<(f64, f64)> = around(radius).collect();
        let differences = places
            .iter()
            .map(|&(dx, dy)| {
                let rim = |scale: f64| {
                    let spot = sample(pixels, (dx.mul_add(scale, cx), dy.mul_add(scale, cy)));
                    let copied = taken.at((dx * scale, dy * scale));
                    std::array::from_fn(|c| spot[c] - copied[c])
                };
                let (inner, outer): ([f64; 3], [f64; 3]) = (rim(1.05), rim(1.2));
                std::array::from_fn(|c| f64::midpoint(inner[c], outer[c]))
            })
            .collect();
        Self { places, differences }
    }

    /// The shift at an offset inside the spot: the rim's differences,
    /// each weighed by how near it is.
    fn shift(&self, (dx, dy): (f64, f64)) -> [f64; 3] {
        let mut total = [0.0; 3];
        let mut weights = 0.0;
        for (&(px, py), difference) in self.places.iter().zip(&self.differences) {
            let weight = 1.0 / (dx - px).hypot(dy - py).powi(2).max(1e-6);
            weights += weight;
            for (sum, part) in total.iter_mut().zip(difference) {
                *sum += weight * part;
            }
        }
        total.map(|sum| sum / weights)
    }
}

/// Covers the spot from the copy, fully in the middle and fading out
/// towards its rim.
fn cover(
    pixels: &mut RgbaImage,
    ((cx, cy), radius): ((f64, f64), f64),
    taken: &Taken,
    shift: Option<&Ring>,
) {
    let span = |middle: f64, limit: u32| {
        let low = whole((middle - radius).max(0.0) + 1.0) - 1;
        low..whole(middle + radius + 1.0).min(limit)
    };
    for py in span(cy, pixels.height()) {
        for px in span(cx, pixels.width()) {
            let offset = (f64::from(px) + 0.5 - cx, f64::from(py) + 0.5 - cy);
            let distance = offset.0.hypot(offset.1) / radius;
            if distance < 1.0 {
                let weight = 1.0 - smoothstep(SOLID, 1.0, distance);
                blend(&mut pixels.get_pixel_mut(px, py).0, covering(taken, shift, offset), weight);
            }
        }
    }
}

/// What covers the point at `offset` from the spot's centre: the copy,
/// shifted when healing.
fn covering(taken: &Taken, shift: Option<&Ring>, offset: (f64, f64)) -> [f64; 3] {
    let copied = taken.at(offset);
    let Some(ring) = shift else { return copied };
    let moved = ring.shift(offset);
    std::array::from_fn(|c| copied[c] + moved[c])
}

fn blend(pixel: &mut [u8; 4], new: [f64; 3], weight: f64) {
    for (value, new) in pixel[..3].iter_mut().zip(new) {
        let old = f64::from(*value);
        *value = byte((new - old).mul_add(weight, old));
    }
}

/// The middle of the part nearby that best matches the spot's
/// surroundings and is itself plain: tried in sixteen directions at two
/// distances, keeping inside the picture where it can.
fn best_source(pixels: &RgbaImage, (cx, cy): (f64, f64), radius: f64) -> (f64, f64) {
    let size = (f64::from(pixels.width()), f64::from(pixels.height()));
    let all: Vec<(f64, f64)> = places((cx, cy), radius).collect();
    let reach = radius * 1.3;
    let inside = |&(x, y): &(f64, f64)| {
        x - reach >= 0.0 && y - reach >= 0.0 && x + reach <= size.0 && y + reach <= size.1
    };
    let fits: Vec<(f64, f64)> = all.iter().copied().filter(inside).collect();
    let pool = if fits.is_empty() { all } else { fits };
    let judge = Judge::new(pixels, (cx, cy), radius);
    pool.into_iter()
        .map(|place| (judge.score(place), place))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((cx, cy), |(_, place)| place)
}

/// The places tried: sixteen directions at two distances from the spot.
fn places((cx, cy): (f64, f64), radius: f64) -> impl Iterator<Item = (f64, f64)> {
    [2.2, 3.2].into_iter().flat_map(move |far| {
        (0..16).map(move |k| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / 16.0).sin_cos();
            (cos.mul_add(radius * far, cx), sin.mul_add(radius * far, cy))
        })
    })
}

/// How well a place would cover the spot: how unlike its rim is to the
/// spot's, and how much busier or plainer its middle is than the spot's
/// surroundings. Lower is better.
struct Judge<'a> {
    pixels: &'a RgbaImage,
    rim: Vec<[f64; 3]>,
    plainness: f64,
    radius: f64,
}

impl<'a> Judge<'a> {
    fn new(pixels: &'a RgbaImage, (cx, cy): (f64, f64), radius: f64) -> Self {
        let rim: Vec<[f64; 3]> =
            around(radius * 1.2).map(|(dx, dy)| sample(pixels, (cx + dx, cy + dy))).collect();
        Self { pixels, plainness: spread(&rim), rim, radius }
    }

    fn score(&self, (x, y): (f64, f64)) -> f64 {
        let at = |(dx, dy): (f64, f64)| sample(self.pixels, (x + dx, y + dy));
        let theirs = around(self.radius * 1.2).map(at);
        let unlike: f64 = self.rim.iter().zip(theirs).map(|(a, b)| distance(*a, b)).sum();
        let middle: Vec<[f64; 3]> = inner(self.radius).map(at).collect();
        unlike / f64::from(u32::try_from(AROUND).unwrap_or(1))
            + (spread(&middle) - self.plainness).abs()
    }
}

/// A grid of places inside a circle of `radius`, as offsets.
fn inner(radius: f64) -> impl Iterator<Item = (f64, f64)> {
    (-2..=2).flat_map(move |row| {
        (-2..=2)
            .map(move |column| (f64::from(column) * radius * 0.35, f64::from(row) * radius * 0.35))
    })
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt()
}

/// How far colours stray from their mean, on average.
fn spread(colours: &[[f64; 3]]) -> f64 {
    let count = f64::from(u32::try_from(colours.len()).unwrap_or(1).max(1));
    let mean: [f64; 3] = std::array::from_fn(|c| colours.iter().map(|v| v[c]).sum::<f64>() / count);
    colours.iter().map(|&colour| distance(colour, mean)).sum::<f64>() / count
}

#[cfg(test)]
mod tests;
