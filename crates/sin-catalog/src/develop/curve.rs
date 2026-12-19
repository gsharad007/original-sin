//! A tone curve: points the user placed, joined by a smooth line that never
//! overshoots between them.

use std::collections::BTreeMap;

/// Input levels mapped to output levels. With no points it is the straight
/// line that changes nothing; the ends at black and white are implied
/// unless a point moves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Curve {
    points: Vec<[u8; 2]>,
}

impl Curve {
    /// The most points a curve holds.
    pub const MOST: usize = 16;

    /// A curve through `points`, each an input and its output level. When
    /// two share an input the later wins; the ends where they would be
    /// anyway are left implied, and a curve whose points all lie on the
    /// straight line is the straight line.
    pub fn new(points: impl IntoIterator<Item = [u8; 2]>) -> Self {
        let sorted: BTreeMap<u8, u8> = points.into_iter().map(<(u8, u8)>::from).collect();
        let mut points: Vec<[u8; 2]> = sorted.into_iter().map(<[u8; 2]>::from).collect();
        points.retain(|&point| point != [0, 0] && point != [u8::MAX; 2]);
        points.truncate(Self::MOST);
        if points.iter().all(|[i, o]| i == o) {
            points.clear();
        }
        Self { points }
    }

    /// The points the user placed, by input level.
    #[must_use]
    pub fn points(&self) -> &[[u8; 2]] {
        &self.points
    }

    /// Whether the curve leaves every level as it is.
    #[must_use]
    pub const fn is_straight(&self) -> bool {
        self.points.is_empty()
    }

    /// Every point the line passes through, the ends included.
    #[must_use]
    pub fn knots(&self) -> Vec<[u8; 2]> {
        let first = self.points.first().is_none_or(|p| p[0] > 0);
        let last = self.points.last().is_none_or(|p| p[0] < u8::MAX);
        let start = first.then_some([0, 0]);
        let end = last.then_some([u8::MAX; 2]);
        start.into_iter().chain(self.points.iter().copied()).chain(end).collect()
    }

    /// The output for an input, both from 0 to 1.
    #[must_use]
    pub fn at(&self, value: f64) -> f64 {
        self.line().at(value)
    }

    /// The smooth line through the knots, worked out once to be read at
    /// many levels.
    #[must_use]
    pub fn line(&self) -> Line {
        if self.is_straight() {
            return Line::default();
        }
        let knots: Vec<[f64; 2]> =
            self.knots().iter().map(|k| k.map(|v| f64::from(v) / 255.0)).collect();
        let slopes = slopes(&knots);
        Line { knots, slopes }
    }
}

/// A curve's line: its knots from 0 to 1 and the slope at each. With no
/// knots it is the straight line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    knots: Vec<[f64; 2]>,
    slopes: Vec<f64>,
}

impl Line {
    /// The output for an input, both from 0 to 1.
    #[must_use]
    pub fn at(&self, value: f64) -> f64 {
        let knots = &self.knots;
        if knots.len() < 2 {
            return value;
        }
        let value = value.clamp(0.0, 1.0);
        let k = knots.iter().rposition(|k| k[0] <= value).unwrap_or(0).min(knots.len() - 2);
        let (Some(&from), Some(&to)) = (knots.get(k), knots.get(k + 1)) else { return value };
        let (Some(&slope_0), Some(&slope_1)) = (self.slopes.get(k), self.slopes.get(k + 1)) else {
            return value;
        };
        hermite((from, to), (slope_0, slope_1), value)
    }
}

/// The cubic Hermite curve between two knots with these slopes, at `value`
/// between their inputs.
fn hermite(([x0, y0], [x1, y1]): ([f64; 2], [f64; 2]), slopes: (f64, f64), value: f64) -> f64 {
    let h = x1 - x0;
    let t = (value - x0) / h;
    let (t2, t3) = (t * t, t * t * t);
    let start = 2.0f64.mul_add(t3, -3.0 * t2) + 1.0;
    let start_slope = t3 - 2.0f64.mul_add(t2, -t);
    let end = (-2.0f64).mul_add(t3, 3.0 * t2);
    let end_slope = t3 - t2;
    let tangents = (start_slope * slopes.0).mul_add(h, end_slope * h * slopes.1);
    start.mul_add(y0, end * y1) + tangents
}

/// The slope at each knot, limited as Fritsch and Carlson do so that the
/// line rises or falls between two knots only as they do.
fn slopes(knots: &[[f64; 2]]) -> Vec<f64> {
    let secants: Vec<f64> = (knots.iter().zip(knots.iter().skip(1)))
        .map(|([x0, y0], [x1, y1])| (y1 - y0) / (x1 - x0))
        .collect();
    let (Some(&first), Some(&last)) = (secants.first(), secants.last()) else {
        return vec![0.0; knots.len()];
    };
    let inner = (secants.iter().zip(secants.iter().skip(1))).map(|(&before, &after)| {
        if before * after <= 0.0 { 0.0 } else { f64::midpoint(before, after) }
    });
    let rough: Vec<f64> = std::iter::once(first).chain(inner).chain([last]).collect();
    let mut slopes = Vec::with_capacity(rough.len());
    let mut start = first;
    for (&secant, &end) in secants.iter().zip(rough.iter().skip(1)) {
        let (eased, next) = limited(secant, (start, end));
        slopes.push(eased);
        start = next;
    }
    slopes.push(start);
    slopes
}

/// The slopes at both ends of a stretch, eased where they would make the
/// line overshoot.
fn limited(secant: f64, (start, end): (f64, f64)) -> (f64, f64) {
    if secant.abs() < f64::EPSILON {
        return (0.0, 0.0);
    }
    let (a, b) = (start / secant, end / secant);
    let size = a.hypot(b);
    if size > 3.0 { (3.0 * a * secant / size, 3.0 * b * secant / size) } else { (start, end) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_curve_changes_nothing() {
        let straight = Curve::new([[64, 64], [200, 200]]);
        assert!(straight.is_straight() && Curve::default().is_straight());
        assert_eq!(straight.knots(), [[0, 0], [255, 255]]);
        assert!((straight.at(0.3) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn curves_pass_through_their_points_and_stay_in_step() {
        let s = Curve::new([[64, 40], [192, 215]]);
        assert_eq!(s.points(), [[64, 40], [192, 215]]);
        for [input, output] in s.knots() {
            let (input, output) = (f64::from(input) / 255.0, f64::from(output) / 255.0);
            assert!((s.at(input) - output).abs() < 1e-9);
        }
        let levels: Vec<f64> = (0..=255).map(|l| s.at(f64::from(l) / 255.0)).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]), "a rising curve never falls");
        assert!(levels.iter().all(|&l| (0.0..=1.0).contains(&l)));
        let faded = Curve::new([[0, 30], [255, 220]]);
        assert!((faded.at(0.0) - 30.0 / 255.0).abs() < 1e-9);
        assert_eq!(faded.knots().len(), 2, "moved ends replace the implied ones");
        let ends = Curve::new([[0, 0], [100, 60], [255, 255]]);
        assert_eq!(ends.points(), [[100, 60]], "unmoved ends stay implied");
    }

    #[test]
    fn flat_steps_stay_flat_and_later_points_win() {
        let step = Curve::new([[100, 120], [150, 120], [100, 90]]);
        assert_eq!(step.points(), [[100, 90], [150, 120]]);
        let plateau = Curve::new([[80, 128], [170, 128]]);
        assert!((plateau.at(0.5) - 128.0 / 255.0).abs() < 1e-9, "no bulge between equal knots");
        let many = Curve::new((0..40).map(|i| [i * 6, i * 5]));
        assert_eq!(many.points().len(), Curve::MOST);
        let cliff = Curve::new([[10, 0], [12, 250], [14, 255]]);
        let levels: Vec<f64> = (0..=255).map(|l| cliff.at(f64::from(l) / 255.0)).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1] + 1e-12), "steep rises do not ring");
    }
}
