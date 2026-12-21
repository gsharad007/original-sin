//! Colours for raw files that carry none: a camera's own formats hold no
//! matrix from its colours to anyone else's, and the tables others keep
//! for each camera come under licences the app cannot take. Each such
//! file does hold the camera's own JPEG of the same moment, though, so the
//! sensor is matched to it: a matrix (which takes in the white balance)
//! and a tone curve are fitted that turn the sensor's light into that
//! JPEG, on a grid of small patches. Where the black level is not known
//! the fit finds that too. A fit that cannot match the JPEG, as when the
//! sensor data was misread, is refused.

use image::RgbImage;
use rayon::prelude::*;

use super::develop::{Colour, invert};
use super::sensor::{Readings, filter};
use sin_cast::{NearestFrom, SaturatingFrom};

mod squares;
use squares::matrix;

mod curve;
use curve::{along, curve};

/// Patches across the grid, at most.
const ACROSS: usize = 96;
/// Fewer usable patches than this and nothing is fitted.
const FEWEST: usize = 48;
/// Rounds of fitting the matrix, then the curve.
const ROUNDS: usize = 8;
/// Rounds of finding the black level, at most.
const BLACK_ROUNDS: usize = 6;
/// Knots of the tone curve.
const KNOTS: usize = 24;
/// How strongly the matrix is pulled towards a typical camera's, which
/// keeps it steady when the photo shows few colours.
const PULL: f64 = 0.01;
/// The fit is refused when its patches miss the JPEG by more than this
/// many levels of 255, or when their brightness goes with the JPEG's less
/// than this.
const WORST_MISS: f64 = 20.0;
const LEAST_LIKENESS: f64 = 0.9;

/// A typical camera's matrix from its balanced colours to linear sRGB,
/// each row adding to one; fits are drawn towards it.
const TYPICAL: [[f64; 3]; 3] = [[1.75, -0.65, -0.10], [-0.20, 1.55, -0.35], [0.03, -0.50, 1.47]];

/// Where on the sensor the camera's JPEG lies, in sensor pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Region {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

impl Region {
    /// The camera's JPEG is taken to show the middle of the sensor: all of
    /// it when it is as big as the sensor, else as much as its shape allows.
    pub(super) fn of(width: usize, height: usize, look: (u32, u32)) -> Option<Self> {
        let (wide, long) = (usize::try_from(look.0).ok()?, usize::try_from(look.1).ok()?);
        if [wide, long, width, height].contains(&0) {
            return None;
        }
        let (w, h) = shaped((width, height), (wide, long));
        Some(Self { left: (width - w) / 2, top: (height - h) / 2, width: w, height: h })
    }
}

/// The size of the part of the sensor that has the shape of the camera's
/// own picture: all it shows when the two nearly agree, else the middle cut
/// to its shape.
fn shaped((width, height): (usize, usize), (wide, long): (usize, usize)) -> (usize, usize) {
    let near = |a: usize, b: usize| a <= b && a * 100 >= b * 97;
    if near(wide, width) && near(long, height) {
        (wide, long)
    } else if width * long > height * wide {
        ((height * wide).div_ceil(long).min(width), height)
    } else {
        (width, (width * long).div_ceil(wide).min(height))
    }
}

/// One patch: the sensor's average reading of each colour and its
/// highest reading, and the JPEG's average colour and how much it varies.
#[derive(Clone, Copy, Debug, Default)]
struct Patch {
    raw: [f64; 3],
    peak: u16,
    look: [f64; 3],
    spread: f64,
}

/// What the fit found: the colours to develop with, and the black level
/// of each colour, which it may have corrected.
#[derive(Clone, Debug)]
pub(super) struct Fitted {
    pub colour: Colour,
    pub black: [f32; 3],
}

/// The colours that turn the sensor's light into the camera's JPEG, or
/// none when they cannot be found. `black` is the black level of each
/// colour when the file says it, else a guess the fit corrects.
pub(super) fn fit(
    readings: &Readings,
    region: Region,
    look: &RgbImage,
    (black, known): ([f32; 3], bool),
    white: f32,
) -> Option<Fitted> {
    let patches = patches(readings, region, look)?;
    let white = f64::from(white);
    let mut black = black.map(f64::from);
    if !known {
        black = settled(&patches, black, white)?;
    }
    let model = Model::fit(&patches, black, white, false)?;
    let (miss, likeness) = model.check(&patches, black, white);
    if miss > WORST_MISS || likeness < LEAST_LIKENESS {
        return None;
    }
    let black = black.map(f32::nearest_from);
    Some(Fitted { colour: model.colour()?, black })
}

/// The black level found by fitting with an offset, again and again: each
/// round's offset is less as the black level settles.
fn settled(patches: &[Patch], mut black: [f64; 3], white: f64) -> Option<[f64; 3]> {
    for _ in 0..BLACK_ROUNDS {
        let found = Model::fit(patches, black, white, true)?.black(black, white)?;
        let moved = found.iter().zip(&black).map(|(f, b)| (f - b).abs()).fold(0.0, f64::max);
        black = found;
        if moved < 1.0 {
            break;
        }
    }
    Some(black)
}

/// The grid's patches, each read from the sensor and from the JPEG.
fn patches(readings: &Readings, region: Region, look: &RgbImage) -> Option<Vec<Patch>> {
    let (wide, long) = look.dimensions();
    let across = ACROSS.min(usize::try_from(wide / 4).ok()?).min(region.width / 4);
    let down = (across * region.height + region.width / 2) / region.width.max(1);
    if across < 8 || down < 4 {
        return None;
    }
    let mut patches: Vec<Patch> = (0..down)
        .into_par_iter()
        .flat_map_iter(|row| sensor_row(readings, region, (across, down), row))
        .collect();
    for (patch, (column, row)) in patches.iter_mut().zip(grid((across, down), (wide, long))) {
        (patch.look, patch.spread) = look_patch(look, column, row);
    }
    Some(patches)
}

/// The cells of a grid `across` by `down` over a picture `wide` by `long`
/// pixels, row by row: each cell's first and end column, then its first
/// and end row.
fn grid((across, down): (usize, usize), (wide, long): (u32, u32)) -> Vec<((u32, u32), (u32, u32))> {
    let spans = |count: usize, size: u32| -> Vec<(u32, u32)> {
        let edge =
            |i: usize| u32::try_from(i * usize::saturating_from(size) / count).unwrap_or(size);
        (0..count).map(|i| (edge(i), edge(i + 1))).collect()
    };
    let (columns, rows) = (spans(across, wide), spans(down, long));
    rows.iter().flat_map(|&row| columns.iter().map(move |&column| (column, row))).collect()
}

/// Each colour's sum and count of readings in one patch, and the highest
/// reading of any.
type Sums = ([u64; 3], [u64; 3], u16);

/// One row of patches from the sensor: each colour's average reading
/// and the highest reading of any.
fn sensor_row(
    readings: &Readings,
    region: Region,
    (across, down): (usize, usize),
    row: usize,
) -> Vec<Patch> {
    let mut sums: Vec<Sums> = vec![([0; 3], [0; 3], 0); across];
    let (top, bottom) = (row * region.height / down, (row + 1) * region.height / down);
    for y in region.top + top..region.top + bottom {
        add_line(&mut sums, readings, region, y);
    }
    sums.into_iter().map(averaged).collect()
}

/// Adds sensor line `y`, across the region, to the sums of the patches it
/// crosses.
#[expect(
    clippy::indexing_slicing,
    reason = "hot sensor loop: the line lies inside, as asserted; colours are below three"
)]
fn add_line(sums: &mut [Sums], readings: &Readings, region: Region, y: usize) {
    debug_assert!(
        region.left + region.width <= readings.width
            && (y + 1) * readings.width <= readings.samples.len(),
        "the line lies inside the sensor"
    );
    let across = sums.len();
    let line = &readings.samples[y * readings.width..(y + 1) * readings.width];
    for x in 0..region.width {
        let (sum, count, peak) = &mut sums[x * across / region.width];
        let colour = usize::from(filter(readings.pattern, region.left + x, y));
        let value = line[region.left + x];
        sum[colour] += u64::from(value);
        count[colour] += 1;
        *peak = (*peak).max(value);
    }
}

/// A patch of each colour's average reading, and the highest reading.
fn averaged((sum, count, peak): Sums) -> Patch {
    let mean = |c: usize| {
        sum.get(c).zip(count.get(c)).map_or(0.0, |(&total, &seen)| {
            f64::nearest_from(total) / f64::nearest_from(seen.max(1))
        })
    };
    Patch { raw: std::array::from_fn(mean), peak, ..Patch::default() }
}

/// A patch of the JPEG: its average colour from nought to one, and the
/// spread of its pixels about that.
fn look_patch(
    look: &RgbImage,
    (left, right): (u32, u32),
    (top, bottom): (u32, u32),
) -> ([f64; 3], f64) {
    let pixels: Vec<[f64; 3]> = (top..bottom)
        .flat_map(|y| {
            (left..right).map(move |x| look.get_pixel(x, y).0.map(|v| f64::from(v) / 255.0))
        })
        .collect();
    let count = f64::nearest_from(pixels.len().max(1));
    let total = pixels.iter().fold([0.0; 3], |mut total: [f64; 3], pixel| {
        total.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += value);
        total
    });
    let mean = total.map(|sum| sum / count);
    let spread = pixels
        .iter()
        .map(|pixel| pixel.iter().zip(&mean).map(|(v, m)| (v - m).powi(2)).sum::<f64>() / 3.0)
        .sum::<f64>()
        / count;
    (mean, spread.sqrt())
}

/// The fitted matrix (with an offset when the black level is sought) and
/// tone curve, linear light to a level from nought to one.
#[derive(Clone, Debug)]
struct Model {
    matrix: [[f64; 4]; 3],
    curve: Vec<(f64, f64)>,
}

/// Each patch's camera colours from nought to one, and how much it counts.
fn light(patches: &[Patch], black: [f64; 3], white: f64) -> Vec<([f64; 4], f64)> {
    patches
        .iter()
        .map(|patch| {
            let mut camera = patch.raw;
            for (value, black) in camera.iter_mut().zip(black) {
                *value = (*value - black) / (white - black).max(1.0);
            }
            let clean = patch.look.iter().all(|&v| (0.02..0.97).contains(&v))
                && f64::from(patch.peak) < 0.97f64.mul_add(white - black[1], black[1]);
            let spread = 20.0 * patch.spread;
            let weight = if clean { 1.0 / spread.mul_add(spread, 1.0) } else { 0.0 };
            ([camera[0], camera[1], camera[2], 1.0], weight)
        })
        .collect()
}

impl Model {
    /// Matrix and curve fitted in turn, starting from the sRGB curve.
    fn fit(patches: &[Patch], black: [f64; 3], white: f64, offset: bool) -> Option<Self> {
        let light = light(patches, black, white);
        if light.iter().filter(|(_, weight)| *weight > 0.0).count() < FEWEST {
            return None;
        }
        let looks: Vec<[f64; 3]> = patches.iter().map(|patch| patch.look).collect();
        let mut targets: Vec<[f64; 3]> = looks.iter().map(|look| look.map(linear)).collect();
        let mut model = Self { matrix: [[0.0; 4]; 3], curve: Vec::new() };
        for _ in 0..ROUNDS {
            model.matrix = matrix(&light, &targets, offset)?;
            model.curve = curve(&model, &light, &looks)?;
            targets = looks.iter().map(|look| look.map(|v| model.unbend(v))).collect();
        }
        Some(model)
    }

    fn linear(&self, camera: &[f64; 4]) -> [f64; 3] {
        self.matrix.map(|row| row.iter().zip(camera).map(|(r, c)| r * c).sum())
    }

    /// Linear light to a level, along the curve.
    fn bend(&self, value: f64) -> f64 {
        along(&self.curve, value, false)
    }

    /// A level back to linear light.
    fn unbend(&self, level: f64) -> f64 {
        along(&self.curve, level, true)
    }

    /// The black level the offset says the guess was off by.
    fn black(&self, guess: [f64; 3], white: f64) -> Option<[f64; 3]> {
        let square = self.matrix.map(|row| [row[0], row[1], row[2]]);
        let inverse = invert(square)?;
        let offset = self.matrix.map(|row| row[3]);
        let mut black =
            inverse.map(|row| -row.iter().zip(&offset).map(|(i, o)| i * o).sum::<f64>());
        for (value, guess) in black.iter_mut().zip(guess) {
            *value = value.mul_add(white - guess, guess);
        }
        black.iter().all(|&v| v.is_finite() && (0.0..white * 0.5).contains(&v)).then_some(black)
    }

    /// How far the patches miss the JPEG (root mean square, in levels of
    /// 255, by how much each counts), and how well their brightness goes
    /// with the JPEG's.
    fn check(&self, patches: &[Patch], black: [f64; 3], white: f64) -> (f64, f64) {
        let light = light(patches, black, white);
        let (mut miss, mut weights) = (0.0, 0.0);
        let mut pairs = Vec::with_capacity(patches.len());
        for ((camera, weight), patch) in light.iter().zip(patches) {
            let made = self.linear(camera).map(|v| self.bend(v));
            let error: f64 =
                made.iter().zip(&patch.look).map(|(m, l)| ((m - l) * 255.0).powi(2)).sum();
            miss += weight * error;
            weights += weight;
            pairs.push((brightness(made), brightness(patch.look)));
        }
        ((miss / weights.max(f64::EPSILON)).sqrt(), correlation(&pairs))
    }

    /// The colours to develop with: the white balance the matrix holds,
    /// the rest of the matrix scaled so full light is one, and the curve.
    fn colour(&self) -> Option<Colour> {
        let square = self.matrix.map(|row| [row[0], row[1], row[2]]);
        let (balance, least) = balance_of(invert(square)?)?;
        // WHY: balanced light of one in every colour is full light: one
        let to_srgb = square.map(|mut row| {
            row.iter_mut()
                .zip(&balance)
                .for_each(|(value, balance)| *value = *value / balance / least);
            row
        });
        let tone = self.table(least);
        Some(Colour {
            balance: balance.map(f32::nearest_from),
            to_srgb: to_srgb.map(|row: [f64; 3]| row.map(f32::nearest_from)),
            tone,
        })
    }

    /// The curve as a table over linear light from nought to one, where
    /// one was `full` before the matrix was scaled. It runs from black,
    /// through the knots, to white at full light.
    fn table(&self, full: f64) -> Vec<u16> {
        let steps = super::develop::STEPS;
        let mut knots = vec![(0.0, 0.0)];
        knots.extend(self.curve.iter().map(|&(x, y)| (x / full, y)).filter(|&(x, _)| x < 1.0));
        knots.push((1.0, 1.0));
        (0..steps)
            .map(|index| {
                let level =
                    along(&knots, f64::nearest_from(index) / f64::nearest_from(steps - 1), false);
                u16::saturating_from((level * 65_535.0).round().clamp(0.0, 65_535.0))
            })
            .collect()
    }
}

/// The white balance an inverse matrix holds, scaled so its least is one,
/// and that least before scaling; none if a colour gets no light.
fn balance_of(inverse: [[f64; 3]; 3]) -> Option<([f64; 3], f64)> {
    let white: [f64; 3] = inverse.map(|row| row.iter().sum());
    if white.iter().any(|&v| v <= 0.0 || !v.is_finite()) {
        return None;
    }
    let balance = white.map(|v| 1.0 / v);
    let least = balance.iter().copied().fold(f64::INFINITY, f64::min);
    Some((balance.map(|v| v / least), least))
}

/// An sRGB level from nought to one as linear light.
fn linear(level: f64) -> f64 {
    if level <= 0.040_45 { level / 12.92 } else { ((level + 0.055) / 1.055).powf(2.4) }
}

fn brightness(colour: [f64; 3]) -> f64 {
    0.2126f64.mul_add(colour[0], 0.7152f64.mul_add(colour[1], 0.0722 * colour[2]))
}

/// How closely two measures go together, from minus one to one.
fn correlation(pairs: &[(f64, f64)]) -> f64 {
    let count = f64::nearest_from(pairs.len().max(1));
    let (ma, mb) = pairs.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
    let (ma, mb) = (ma / count, mb / count);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in pairs {
        ab = (x - ma).mul_add(y - mb, ab);
        aa += (x - ma).powi(2);
        bb += (y - mb).powi(2);
    }
    ab / (aa * bb).sqrt().max(f64::EPSILON)
}

#[cfg(test)]
mod tests;
