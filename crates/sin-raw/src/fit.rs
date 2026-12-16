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

/// The matrix each colour of the JPEG is best made from, by least squares
/// weighted by how much each patch counts, pulled towards a typical
/// camera's matrix with this photo's white balance.
fn matrix(light: &[([f64; 4], f64)], targets: &[[f64; 3]], offset: bool) -> Option<[[f64; 4]; 3]> {
    let size = if offset { 4 } else { 3 };
    let mut normal = [[0.0; 4]; 4];
    for (camera, weight) in light {
        for (row, &across) in normal.iter_mut().zip(camera).take(size) {
            for (cell, &down) in row.iter_mut().zip(camera).take(size) {
                *cell = (weight * across).mul_add(down, *cell);
            }
        }
    }
    let gains = gains(light, targets, &normal);
    let pull = PULL * (normal[0][0] + normal[1][1] + normal[2][2]) / 3.0;
    let mut matrix = [[0.0; 4]; 3];
    for (row, (out, usual)) in matrix.iter_mut().zip(TYPICAL).enumerate() {
        let mut typical = [0.0; 4];
        typical.iter_mut().zip(usual).zip(gains).for_each(|((t, u), g)| *t = u * g);
        *out = matrix_row(light, targets, row, (normal, size), (pull, typical))?;
    }
    Some(matrix)
}

/// The white balance alone, each colour from its own.
fn gains(light: &[([f64; 4], f64)], targets: &[[f64; 3]], normal: &[[f64; 4]; 4]) -> [f64; 3] {
    let mut top = [0.0; 3];
    for ((camera, weight), target) in light.iter().zip(targets) {
        top.iter_mut().zip(camera).zip(target).for_each(|((sum, c), t)| *sum += weight * c * t);
    }
    let diagonal = [normal[0][0], normal[1][1], normal[2][2]];
    let mut gains = top;
    gains.iter_mut().zip(diagonal).for_each(|(gain, d)| *gain /= d.max(f64::EPSILON));
    gains
}

/// One row of the matrix: the normal equations of the patches with the
/// pull towards the typical row added.
#[expect(
    clippy::indexing_slicing,
    reason = "k runs below size, at most four as asserted, over arrays of four; row is below three"
)]
fn matrix_row(
    light: &[([f64; 4], f64)],
    targets: &[[f64; 3]],
    row: usize,
    (mut system, size): ([[f64; 4]; 4], usize),
    (pull, typical): (f64, [f64; 4]),
) -> Option<[f64; 4]> {
    debug_assert!(size <= 4 && row < 3, "a row of a three by four matrix");
    let mut right = [0.0; 4];
    for ((camera, weight), target) in light.iter().zip(targets) {
        for k in 0..size {
            right[k] = (weight * camera[k]).mul_add(target[row], right[k]);
        }
    }
    for k in 0..size {
        system[k][k] += pull;
        right[k] = pull.mul_add(typical[k], right[k]);
    }
    solve(system, right, size)
}

/// The tone curve: the JPEG's level against the matrix's light, averaged
/// in bins spaced evenly by stops and made to rise.
fn curve(model: &Model, light: &[([f64; 4], f64)], looks: &[[f64; 3]]) -> Option<Vec<(f64, f64)>> {
    let mut points: Vec<(f64, f64, f64)> = light
        .iter()
        .zip(looks)
        .filter(|((_, weight), _)| *weight > 0.0)
        .flat_map(|((camera, weight), look)| {
            let made = model.linear(camera);
            made.into_iter().zip(*look).map(move |(m, l)| (m, l, *weight))
        })
        .filter(|(x, _, _)| *x > 1e-5)
        .map(|(x, y, w)| (x.log2(), y, w))
        .collect();
    if points.len() < FEWEST {
        return None;
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    knots(&binned(&points))
}

/// Points of stops of light, level and weight, sorted by light, summed
/// into bins of light and level, each with its weight.
fn binned(points: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> {
    let last = f64::nearest_from(points.len().saturating_sub(1));
    let at = |share: f64| points.get(usize::saturating_from(last * share)).map_or(0.0, |p| p.0);
    let (low, high) = (at(0.005), at(0.995));
    let width = ((high - low) / f64::nearest_from(KNOTS)).max(f64::EPSILON);
    let mut bins = vec![(0.0, 0.0, 0.0); KNOTS];
    for &(x, y, w) in points {
        let bin = usize::saturating_from(((x - low) / width).max(0.0)).min(KNOTS - 1);
        if let Some(bin) = bins.get_mut(bin) {
            *bin = (w.mul_add(x.exp2(), bin.0), w.mul_add(y, bin.1), bin.2 + w);
        }
    }
    bins
}

/// The bins' averages as knots, each level no lower than the last.
fn knots(bins: &[(f64, f64, f64)]) -> Option<Vec<(f64, f64)>> {
    let mut highest = 0.0_f64;
    let knots: Vec<(f64, f64)> = bins
        .iter()
        .filter(|bin| bin.2 > 0.0)
        .map(|&(x, y, w)| {
            highest = highest.max(y / w);
            (x / w, highest)
        })
        .collect();
    (knots.len() >= 4).then_some(knots)
}

/// A value along a curve of knots, or back along it, straight between
/// knots and level past the ends.
fn along(knots: &[(f64, f64)], value: f64, back: bool) -> f64 {
    let pick = |knot: &(f64, f64)| if back { (knot.1, knot.0) } else { *knot };
    let (Some(first), Some(last)) = (knots.first().map(pick), knots.last().map(pick)) else {
        return value;
    };
    if value <= first.0 {
        return first.1;
    }
    if value >= last.0 {
        return last.1;
    }
    let after = knots.iter().map(pick).position(|(x, _)| x > value).unwrap_or(knots.len() - 1);
    let (Some(before), Some(next)) = (knots.get(after.max(1) - 1), knots.get(after)) else {
        return value;
    };
    let ((x0, y0), (x1, y1)) = (pick(before), pick(next));
    if x1 - x0 <= f64::EPSILON { y1 } else { y0 + (y1 - y0) * (value - x0) / (x1 - x0) }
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

/// Solves a small system by Gaussian elimination, picking the largest
/// pivot; none when it has no single answer.
#[expect(
    clippy::indexing_slicing,
    reason = "rows, columns and pivots run below size, at most four as asserted, over arrays of four"
)]
fn solve(mut system: [[f64; 4]; 4], mut right: [f64; 4], size: usize) -> Option<[f64; 4]> {
    debug_assert!(size <= 4, "a system of at most four unknowns");
    for column in 0..size {
        let pivot = (column..size)
            .max_by(|&a, &b| system[a][column].abs().total_cmp(&system[b][column].abs()))?;
        if system[pivot][column].abs() < 1e-12 {
            return None;
        }
        system.swap(column, pivot);
        right.swap(column, pivot);
        for row in column + 1..size {
            let factor = system[row][column] / system[column][column];
            for k in column..size {
                system[row][k] = (-factor).mul_add(system[column][k], system[row][k]);
            }
            right[row] = (-factor).mul_add(right[column], right[row]);
        }
    }
    back_substituted(&system, &right, size)
}

/// The answer of a system already made triangular.
#[expect(
    clippy::indexing_slicing,
    reason = "rows and k run below size, at most four as asserted, over arrays of four"
)]
fn back_substituted(system: &[[f64; 4]; 4], right: &[f64; 4], size: usize) -> Option<[f64; 4]> {
    debug_assert!(size <= 4, "a system of at most four unknowns");
    let mut out = [0.0; 4];
    for row in (0..size).rev() {
        let known: f64 = (row + 1..size).map(|k| system[row][k] * out[k]).sum();
        out[row] = (right[row] - known) / system[row][row];
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
mod tests;
