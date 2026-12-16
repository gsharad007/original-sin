//! How one photo lies against another, found from their matched corners.
//!
//! On the cylinder a photo lies against its neighbour by a slide, a small
//! turn if the camera was tilted, and a scale near one if the focal length
//! is a little off: a similarity. Matches that agree with one are found by
//! RANSAC (Fischler and Bolles, 1981): similarities through two matches
//! picked at random are tried, and the one most matches agree with is
//! fitted again to all of them.

use super::features::{self, Feature};

/// Similarities tried for each pair of photos.
const TRIES: usize = 600;
/// How near a match must come to agree, in pixels of the small photos.
const NEAR: f64 = 3.0;
/// The most a neighbour may be scaled against a photo.
const SCALED: f64 = 1.12;
/// The most a neighbour may be turned against a photo, in radians.
const TURNED: f64 = 0.3;
/// The fewest agreeing matches for two photos to be taken as overlapping.
const FEWEST: usize = 12;

/// A point on a cylinder.
pub(super) type Point = (f64, f64);

/// A turn, a scale and a slide of the plane, taking `(u, v)` to
/// `(a u - b v + x, b u + a v + y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Similarity {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// Two photos found to overlap: the corners that match, each in the first
/// photo and in the second, and how the first photo's cylinder lies on the
/// second's.
#[derive(Clone, Debug)]
pub(super) struct Link {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) pairs: Vec<(Point, Point)>,
    pub(super) map: Similarity,
}

impl Similarity {
    pub(super) const SAME: Self = Self { a: 1.0, b: 0.0, x: 0.0, y: 0.0 };

    pub(super) fn apply(self, (u, v): Point) -> Point {
        (self.a.mul_add(u, -self.b * v) + self.x, self.b.mul_add(u, self.a * v) + self.y)
    }

    pub(super) fn inverse(self) -> Self {
        let size = self.a.mul_add(self.a, self.b * self.b);
        let (a, b) = (self.a / size, -self.b / size);
        let (x, y) = Self { a, b, x: 0.0, y: 0.0 }.apply((self.x, self.y));
        Self { a, b, x: -x, y: -y }
    }

    /// This one, then `other`.
    pub(super) fn then(self, other: Self) -> Self {
        let (x, y) = other.apply((self.x, self.y));
        Self {
            a: other.a.mul_add(self.a, -other.b * self.b),
            b: other.b.mul_add(self.a, other.a * self.b),
            x,
            y,
        }
    }

    pub(super) fn scale(self) -> f64 {
        self.a.hypot(self.b)
    }

    pub(super) fn angle(self) -> f64 {
        self.b.atan2(self.a)
    }
}

/// How the photos lie against each other, if their corners show they
/// overlap.
pub(super) fn link(from: usize, to: usize, first: &[Feature], second: &[Feature]) -> Option<Link> {
    let pairs: Vec<(Point, Point)> = features::matches(first, second)
        .into_iter()
        .filter_map(|(a, b)| Some((first.get(a)?.at, second.get(b)?.at)))
        .collect();
    let agreeing = agreeing(&pairs)?;
    let kept: Vec<(Point, Point)> =
        agreeing.iter().filter_map(|&at| pairs.get(at).copied()).collect();
    let enough = f64::from(u32::try_from(kept.len()).unwrap_or(u32::MAX))
        > 0.22_f64.mul_add(f64::from(u32::try_from(pairs.len()).unwrap_or(u32::MAX)), 6.0);
    let map = fitted(&kept)?;
    (kept.len() >= FEWEST && enough && plausible(map)).then_some(Link {
        from,
        to,
        pairs: kept,
        map,
    })
}

/// The matches that agree with the similarity most of them agree with.
fn agreeing(pairs: &[(Point, Point)]) -> Option<Vec<usize>> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut best: Vec<usize> = Vec::new();
    for _ in 0..TRIES {
        let (first, second) = (random.below(pairs.len())?, random.below(pairs.len())?);
        let ends = pairs.get(first).zip(pairs.get(second));
        let found = ends.and_then(|(&one, &two)| through(one, two));
        let Some(map) = found.filter(|map| plausible(*map)) else { continue };
        let found = within(pairs, map);
        if found.len() > best.len() {
            best = found;
        }
    }
    for _ in 0..2 {
        let kept: Vec<(Point, Point)> =
            best.iter().filter_map(|&at| pairs.get(at).copied()).collect();
        best = within(pairs, fitted(&kept)?);
    }
    Some(best)
}

/// The matches a similarity takes near enough to their partners.
fn within(pairs: &[(Point, Point)], map: Similarity) -> Vec<usize> {
    let near = |(from, to): &(Point, Point)| {
        let (u, v) = map.apply(*from);
        (u - to.0).hypot(v - to.1) < NEAR
    };
    pairs.iter().enumerate().filter(|(_, pair)| near(pair)).map(|(at, _)| at).collect()
}

/// The similarity that takes both matches' first points to their second.
fn through(
    (from, to): (Point, Point),
    (other_from, other_to): (Point, Point),
) -> Option<Similarity> {
    let (du, dv) = (other_from.0 - from.0, other_from.1 - from.1);
    let (eu, ev) = (other_to.0 - to.0, other_to.1 - to.1);
    let size = du.mul_add(du, dv * dv);
    if size < 1.0 {
        return None;
    }
    let (a, b) = (eu.mul_add(du, ev * dv) / size, ev.mul_add(du, -eu * dv) / size);
    let moved = Similarity { a, b, x: 0.0, y: 0.0 }.apply(from);
    Some(Similarity { a, b, x: to.0 - moved.0, y: to.1 - moved.1 })
}

/// The similarity that takes the first points nearest their second, by
/// least squares.
pub(super) fn fitted(pairs: &[(Point, Point)]) -> Option<Similarity> {
    let count = f64::from(u32::try_from(pairs.len()).ok()?);
    if pairs.len() < 2 {
        return None;
    }
    let sum = |pick: fn(&(Point, Point)) -> f64| pairs.iter().map(pick).sum::<f64>() / count;
    let (pu, pv) = (sum(|pair| pair.0.0), sum(|pair| pair.0.1));
    let (qu, qv) = (sum(|pair| pair.1.0), sum(|pair| pair.1.1));
    let (mut dot, mut cross, mut size) = (0.0, 0.0, 0.0);
    for ((u, v), (s, t)) in pairs {
        let (u, v, s, t) = (u - pu, v - pv, s - qu, t - qv);
        dot += u.mul_add(s, v * t);
        cross += u.mul_add(t, -v * s);
        size += u.mul_add(u, v * v);
    }
    if size <= 0.0 {
        return None;
    }
    let (a, b) = (dot / size, cross / size);
    let moved = Similarity { a, b, x: 0.0, y: 0.0 }.apply((pu, pv));
    Some(Similarity { a, b, x: qu - moved.0, y: qv - moved.1 })
}

/// Whether a similarity is one a turning camera could give.
fn plausible(map: Similarity) -> bool {
    (1.0 / SCALED..SCALED).contains(&map.scale()) && map.angle().abs() < TURNED
}

/// A small generator of numbers that look random, the same every time.
struct Random(u64);

impl Random {
    /// A number below `count`, or none if there is nothing to pick.
    fn below(&mut self, count: usize) -> Option<usize> {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let count = u64::try_from(count).ok().filter(|count| *count > 0)?;
        usize::try_from(self.0 % count).ok()
    }
}
