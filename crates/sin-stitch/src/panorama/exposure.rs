//! Evening out the light of photos taken at different exposures, so that
//! the sky does not change in steps across the panorama.
//!
//! Where two photos overlap they show the same light, so each photo's
//! light is multiplied, channel by channel, by what makes the means of
//! every overlap agree, by least squares on their logarithms (after Brown
//! and Lowe, 2007). The anchor keeps its own light.

use super::fit::{Link, Similarity};
use super::layout::Normal;
use super::lens::Lens;
use sin_cast::SaturatingFrom;
use sin_output::made::Deep;

/// Every so many pixels of an overlap are compared.
const STEP: usize = 2;
/// Fewer samples than this in an overlap say too little.
const FEWEST: u32 = 100;
/// Samples near black or white are left out: their light is not known.
const DARKEST: u16 = 1300;
const LIGHTEST: u16 = 64_000;
/// The most a photo's light is multiplied or divided by.
const MOST: f64 = 4.0;

/// One photo, small, where it lies on the panorama.
pub(super) struct Placed<'a> {
    pub(super) picture: &'a Deep,
    pub(super) lens: Lens,
    pub(super) place: Similarity,
}

/// The normal equations of each channel: the unknowns are the logarithms
/// of the gains of every photo but the anchor.
type Equations = [Normal; 3];

/// What each photo's light is multiplied by, channel by channel.
pub(super) fn gains(photos: &[Placed<'_>], anchor: usize, links: &[Link]) -> Vec<[f64; 3]> {
    let size = photos.len().saturating_sub(1);
    let logs = equations(photos, anchor, links)
        .map(|normal| normal.solve().unwrap_or_else(|| vec![0.0; size]));
    let gain = |logs: &Vec<f64>, photo: usize| {
        let log = unknown(anchor, photo).and_then(|at| logs.get(at));
        log.map_or(1.0, |log| log.exp().clamp(1.0 / MOST, MOST))
    };
    (0..photos.len()).map(|photo| logs.each_ref().map(|logs| gain(logs, photo))).collect()
}

/// Where a photo's gain is among the unknowns; the anchor's is not.
fn unknown(anchor: usize, photo: usize) -> Option<usize> {
    (photo != anchor).then(|| photo - usize::from(photo > anchor))
}

/// That the light of each overlap agrees, for each channel.
fn equations(photos: &[Placed<'_>], anchor: usize, links: &[Link]) -> Equations {
    let size = photos.len().saturating_sub(1);
    let mut equations = [0; 3].map(|_| Normal::new(size));
    for link in links {
        let ends = photos.get(link.from).zip(photos.get(link.to));
        let Some((first, second, count)) = ends.and_then(|(from, to)| means(from, to)) else {
            continue;
        };
        let weight = f64::from(count).sqrt();
        let mut row = vec![0.0; size];
        for (photo, sign) in [(link.from, 1.0), (link.to, -1.0)] {
            if let Some(slot) = unknown(anchor, photo).and_then(|at| row.get_mut(at)) {
                *slot = sign * weight;
            }
        }
        for ((normal, first), second) in equations.iter_mut().zip(first).zip(second) {
            normal.add(&row, weight * (second.ln() - first.ln()));
        }
    }
    equations
}

/// The mean light of each photo, channel by channel, where they overlap,
/// and how many samples were taken.
fn means(first: &Placed<'_>, second: &Placed<'_>) -> Option<([f64; 3], [f64; 3], u32)> {
    let onto_second = first.place.then(second.place.inverse());
    let (mut sums, mut count) = ([[0.0; 3]; 2], 0_u32);
    let (width, height) = first.picture.dimensions();
    let pixels =
        (0..height).step_by(STEP).flat_map(|y| (0..width).step_by(STEP).map(move |x| (x, y)));
    for pair in pixels.filter_map(|pixel| both(first, second, onto_second, pixel)) {
        for (sums, pixel) in sums.iter_mut().zip(pair) {
            sums.iter_mut().zip(pixel).for_each(|(sum, sample)| *sum += linear(sample));
        }
        count += 1;
    }
    let total = f64::from(count);
    (count >= FEWEST)
        .then(|| (sums[0].map(|sum| sum / total), sums[1].map(|sum| sum / total), count))
}

/// The first photo's pixel and the second's at the same place, if the
/// second holds it and neither is near black or white.
fn both(
    first: &Placed<'_>,
    second: &Placed<'_>,
    onto_second: Similarity,
    (x, y): (u32, u32),
) -> Option<[[u16; 3]; 2]> {
    let there = second.lens.back(onto_second.apply(first.lens.onto((f64::from(x), f64::from(y)))));
    let here = first.picture.get_pixel(x, y).0;
    let there = second
        .lens
        .holds(there)
        .then(|| second.picture.get_pixel(nearest(there.0), nearest(there.1)).0)?;
    let known = here.iter().chain(&there).all(|sample| (DARKEST..=LIGHTEST).contains(sample));
    known.then_some([here, there])
}

/// The pixel nearest a place within a photo.
fn nearest(at: f64) -> u32 {
    u32::saturating_from(at.round().max(0.0))
}

/// The light a 16-bit sRGB sample stands for, from 0 to 1.
pub(super) fn linear(sample: u16) -> f64 {
    let value = f64::from(sample) / 65535.0;
    if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

/// The 16-bit sRGB sample that stands for `light`, from 0 to 1.
pub(super) fn encoded(light: f64) -> u16 {
    let light = light.clamp(0.0, 1.0);
    let value = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055f64.mul_add(light.powf(1.0 / 2.4), -0.055)
    };
    sample(value)
}

fn sample(value: f64) -> u16 {
    u16::saturating_from((value.clamp(0.0, 1.0) * 65535.0).round())
}

/// Each 16-bit sample of a channel, its light multiplied by `gain`.
pub(super) fn table(gain: f64) -> Vec<u16> {
    (0..=u16::MAX).map(|sample| encoded(linear(sample) * gain)).collect()
}
