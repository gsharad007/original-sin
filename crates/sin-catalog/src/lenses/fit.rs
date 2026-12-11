//! A lens's measurements worked out for one shot as lensfun works them
//! out: the bend and the fringes along a Hermite spline through the two
//! measured focal lengths either side, each term first multiplied by
//! its focal length where lensfun's does; the shading weighted by the
//! inverse distance to each measurement in focal length, aperture and
//! focus distance.

use std::mem::discriminant;

use super::{Glass, Shot, number};
use crate::develop::{Bend, Fringe, Profile, Term};
use crate::xml::Element;

/// The shading measured at a focal length, aperture and distance.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shade {
    focal: f64,
    aperture: f64,
    distance: f64,
    terms: [f64; 3],
}

impl Shade {
    /// Lensfun's distance between this measurement and a shot: focal
    /// lengths over the lens's span, apertures as four over the f-number,
    /// focus distances as a tenth over the metres.
    fn apart(&self, (focal, aperture, distance): (f64, f64, f64), span: f64) -> f64 {
        let focal = (self.focal - focal) / span;
        let aperture = 4.0 / self.aperture - 4.0 / aperture;
        let distance = (self.distance.recip() - distance.recip()) / 10.0;
        focal.hypot(aperture).hypot(distance)
    }
}

/// Where no focus distance is known, it is taken as far away, as
/// darktable and others take it.
const FAR: f64 = 1000.0;
/// How sharply nearer shading measurements outweigh further ones.
const POWER: f64 = 3.5;

type Measurements = (Vec<(f64, Bend)>, Vec<(f64, Fringe)>, Vec<Shade>);

/// The measurements of a lens's calibration.
pub(super) fn measurements(calibration: &Element) -> Measurements {
    let mut found: Measurements = (Vec::new(), Vec::new(), Vec::new());
    for element in calibration.elements() {
        match element.name.local.as_str() {
            "distortion" => found.0.extend(bend(element)),
            "tca" => found.1.extend(fringe(element)),
            "vignetting" => found.2.extend(shade(element)),
            _ => {}
        }
    }
    found
}

/// The focal lengths measured, when the lens does not give its own.
pub(super) fn reach(
    bends: &[(f64, Bend)],
    fringes: &[(f64, Fringe)],
    shades: &[Shade],
) -> Option<(f64, f64)> {
    let focals = bends.iter().map(|(f, _)| *f).chain(fringes.iter().map(|(f, _)| *f));
    let focals: Vec<f64> = focals.chain(shades.iter().map(|shade| shade.focal)).collect();
    let low = focals.iter().copied().reduce(f64::min)?;
    Some((low, focals.iter().copied().fold(low, f64::max)))
}

fn model(element: &Element) -> String {
    let attr =
        element.attrs.iter().find(|attr| attr.name.ns.is_none() && attr.name.local == "model");
    attr.map(crate::xml::Attr::value).unwrap_or_default()
}

/// The named terms of a measurement, each its default where left out.
fn terms(element: &Element, named: &[(&str, f64)]) -> Option<Vec<Term>> {
    named.iter().map(|&(name, default)| term(number(element, name).unwrap_or(default))).collect()
}

#[expect(clippy::cast_possible_truncation, reason = "the database's own precision is single")]
fn term(value: f64) -> Option<Term> {
    Term::new(value as f32)
}

fn bend(element: &Element) -> Option<(f64, Bend)> {
    let named: &[(&str, f64)] = match model(element).as_str() {
        "poly3" => &[("k1", 0.0)],
        "poly5" => &[("k1", 0.0), ("k2", 0.0)],
        "ptlens" => &[("a", 0.0), ("b", 0.0), ("c", 0.0)],
        _ => return None,
    };
    let bend = Bend::named(&model(element))?.with(&terms(element, named)?)?;
    Some((number(element, "focal")?, bend))
}

fn fringe(element: &Element) -> Option<(f64, Fringe)> {
    let named: &[(&str, f64)] = match model(element).as_str() {
        "linear" => &[("kr", 1.0), ("kb", 1.0)],
        "poly3" => &[("vr", 1.0), ("vb", 1.0), ("cr", 0.0), ("cb", 0.0), ("br", 0.0), ("bb", 0.0)],
        _ => return None,
    };
    let fringe = Fringe::named(&model(element))?.with(&terms(element, named)?)?;
    Some((number(element, "focal")?, fringe))
}

fn shade(element: &Element) -> Option<Shade> {
    (model(element) == "pa").then_some(())?;
    let k = |name| number(element, name).unwrap_or(0.0);
    Some(Shade {
        focal: number(element, "focal")?,
        aperture: number(element, "aperture")?,
        distance: number(element, "distance").unwrap_or(FAR),
        terms: [k("k1"), k("k2"), k("k3")],
    })
}

impl Glass {
    /// The lens's faults for a shot on a camera of crop factor `crop`.
    pub(super) fn profile(&self, shot: &Shot, crop: f64) -> Option<Profile> {
        let focal = match self.focal {
            _ if shot.focal > 0.0 => shot.focal,
            Some((low, high)) if (low - high).abs() < f64::EPSILON => low,
            _ => return None,
        };
        let bend = along(&self.bends, focal, Bend::terms, Bend::with, |_| true);
        let fringe = along(&self.fringes, focal, Fringe::terms, Fringe::with, |at| at >= 2);
        let distance = shot.distance.filter(|d| *d > 0.0).unwrap_or(FAR);
        let shade = shot.aperture.and_then(|aperture| self.shade(focal, aperture, distance));
        if bend.is_none() && fringe.is_none() && shade.is_none() {
            return None;
        }
        Some(Profile {
            bend,
            fringe,
            shade,
            scale: term(self.crop / crop)?,
            aspect: term(self.aspect)?,
        })
    }

    /// The shading at a focal length, aperture and distance, weighted
    /// from the measurements near it; none when none is near.
    fn shade(&self, focal: f64, aperture: f64, distance: f64) -> Option<[Term; 3]> {
        let (low, high) = self.focal.unwrap_or((focal, focal));
        let span = if high > low { high - low } else { 1.0 };
        let apart = |shade: &Shade| shade.apart((focal, aperture, distance), span);
        let (mut sums, mut total, mut closest) = ([0.0; 3], 0.0, f64::MAX);
        for shade in &self.shades {
            let apart = apart(shade);
            if apart < 1e-4 {
                return three(shade.terms);
            }
            let weight = apart.powf(POWER).recip();
            sums.iter_mut()
                .zip(shade.terms)
                .for_each(|(sum, term)| *sum = weight.mul_add(term, *sum));
            (total, closest) = (total + weight, closest.min(apart));
        }
        (closest <= 1.0 && total > 0.0).then(|| three(sums.map(|sum| sum / total)))?
    }
}

fn three(values: [f64; 3]) -> Option<[Term; 3]> {
    let [a, b, c] = values.map(term);
    Some([a?, b?, c?])
}

/// A measurement at `focal`: the one taken there, the nearest when all
/// lie one side, or else lensfun's spline between the two either side.
/// Only measurements of the first model given are used. Where `scaled`
/// says so of a term, it is multiplied by its focal length before the
/// spline and divided after.
fn along<M: Copy>(
    measured: &[(f64, M)],
    focal: f64,
    terms: fn(M) -> Vec<Term>,
    with: fn(M, &[Term]) -> Option<M>,
    scaled: fn(usize) -> bool,
) -> Option<M> {
    let first = measured.first()?.1;
    let same: Vec<(f64, M)> =
        measured.iter().copied().filter(|(_, m)| discriminant(m) == discriminant(&first)).collect();
    if let Some(&(_, exact)) = same.iter().find(|(f, _)| (f - focal).abs() < f64::EPSILON) {
        return Some(exact);
    }
    let [far_below, below] = nearest(&same, |f| f < focal, |a, b| a > b);
    let [far_above, above] = nearest(&same, |f| f > focal, |a, b| a < b);
    let (Some(below), Some(above)) = (below, above) else {
        return below.or(above).map(|(_, m)| m);
    };
    let t = (focal - below.0) / (above.0 - below.0);
    let mixed = spline([far_below, Some(below), Some(above), far_above], (focal, t), terms, scaled);
    with(first, &mixed?)
}

/// Each term along the spline through four measurements, the outer two
/// perhaps missing, at `t` of the way from the second to the third.
fn spline<M: Copy>(
    points: [Option<(f64, M)>; 4],
    (focal, t): (f64, f64),
    terms: fn(M) -> Vec<Term>,
    scaled: fn(usize) -> bool,
) -> Option<Vec<Term>> {
    let factor = |at: usize, f: f64| if scaled(at) { f } else { 1.0 };
    let values = |(f, m): (f64, M)| -> Vec<f64> {
        terms(m).iter().enumerate().map(|(at, term)| term.get() * factor(at, f)).collect()
    };
    let [y1, y2, y3, y4] = points.map(|point| point.map(values));
    let (y2, y3) = (y2?, y3?);
    let side = |y: &Option<Vec<f64>>, at: usize| y.as_ref().map(|y| y[at]);
    let mixed = (0..y2.len()).map(|at| hermite(side(&y1, at), y2[at], y3[at], side(&y4, at), t));
    mixed.enumerate().map(|(at, value)| term(value / factor(at, focal))).collect()
}

/// The two measurements nearest `focal` on one side: the further, then
/// the nearer.
fn nearest<M: Copy>(
    measured: &[(f64, M)],
    side: impl Fn(f64) -> bool,
    nearer: impl Fn(f64, f64) -> bool,
) -> [Option<(f64, M)>; 2] {
    let mut found: [Option<(f64, M)>; 2] = [None, None];
    for &(f, m) in measured.iter().filter(|(f, _)| side(*f)) {
        match found {
            [_, Some((best, _))] if !nearer(f, best) => {
                if found[0].is_none_or(|(second, _)| nearer(f, second)) {
                    found[0] = Some((f, m));
                }
            }
            [_, best] => found = [best, Some((f, m))],
        }
    }
    found
}

/// Lensfun's Hermite spline between `y2` and `y3`, its slopes from the
/// points either side, or from the two themselves where one is missing.
fn hermite(y1: Option<f64>, y2: f64, y3: f64, y4: Option<f64>, t: f64) -> f64 {
    let before = y1.map_or(y3 - y2, |y1| (y3 - y1) * 0.5);
    let after = y4.map_or(y3 - y2, |y4| (y4 - y2) * 0.5);
    // The four Hermite bases at t, in Horner's form.
    let (t2, rest) = (t * t, t - 1.0);
    let start = (2.0f64.mul_add(t, -3.0) * t2).mul_add(y2, y2);
    let end = ((-2.0f64).mul_add(t, 3.0) * t2).mul_add(y3, start);
    let leaving = (rest * rest * t).mul_add(before, end);
    (rest * t2).mul_add(after, leaving)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::lenses) fn term(value: f64) -> Term {
        super::term(value).expect("finite")
    }

    pub(in crate::lenses) fn spline(
        y1: Option<f64>,
        y2: f64,
        y3: f64,
        y4: Option<f64>,
        t: f64,
    ) -> f64 {
        hermite(y1, y2, y3, y4, t)
    }

    #[test]
    fn the_spline_passes_through_its_ends_and_follows_a_line() {
        let ends = |t| hermite(Some(0.0), 1.0, 3.0, Some(4.0), t);
        assert!((ends(0.0) - 1.0).abs() < 1e-12 && (ends(1.0) - 3.0).abs() < 1e-12);
        assert!((hermite(Some(0.0), 1.0, 2.0, Some(3.0), 0.25) - 1.25).abs() < 1e-12);
        assert!((hermite(None, 1.0, 2.0, None, 0.5) - 1.5).abs() < 1e-12);
    }

    #[test]
    fn the_two_nearest_each_side_are_found() {
        let measured =
            [(10.0, 'a'), (14.0, 'b'), (12.0, 'c'), (22.0, 'd'), (30.0, 'e'), (40.0, 'f')];
        let below = nearest(&measured, |f| f < 20.0, |a, b| a > b);
        assert_eq!(below, [Some((12.0, 'c')), Some((14.0, 'b'))]);
        let above = nearest(&measured, |f| f > 20.0, |a, b| a < b);
        assert_eq!(above, [Some((30.0, 'e')), Some((22.0, 'd'))]);
        assert_eq!(nearest(&measured, |f| f > 50.0, |a, b| a < b), [None, None]);
    }
}
