//! Noise reduction, dehazing and clarity. Each smooths with a guided
//! filter (He, Sun and Tang, 2010), which follows the edges of a guide
//! picture and so keeps them: where the guide is flat the input is
//! averaged, and where it changes sharply the input is kept.
//!
//! Noise reduction smooths brightness a little and colour a lot, both
//! along the brightness's edges. Dehazing follows He, Sun and Tang's dark
//! channel (2009): haze lifts the darkest colour of every patch towards
//! the light of the sky, so taking that back clears it. Clarity raises
//! the contrast of the middle-sized detail, the picture less a smooth
//! copy of itself, most in the middle tones.

use rayon::prelude::*;

use super::Deep;
use sin_cast::{NearestFrom, SaturatingFrom};

/// Weights of red, green and blue in brightness.
const LUMA: [f32; 3] = [0.299, 0.587, 0.114];
/// The noise smoothed away at the strongest, as a share of full light,
/// for a picture at full size.
const MOST_NOISE: f32 = 0.06;
/// How far noise reduction reaches for brightness and for colour, in
/// pixels of the picture at full size.
const NOISE_REACH: (f64, f64) = (2.0, 6.0);
/// How much of the haze is taken away at the strongest, and the least
/// light let through, so that the far distance does not turn to noise.
const MOST_DEHAZE: f32 = 0.95;
const LEAST_THROUGH: f32 = 0.1;
/// The side the haze is measured on, and the patch its darkest colour is
/// taken over, in its pixels.
const HAZE_SIDE: usize = 256;
const HAZE_PATCH: usize = 7;

/// A picture's planes of light, from nought to one.
struct Planes {
    width: usize,
    height: usize,
    rgb: [Vec<f32>; 3],
}

impl Planes {
    fn of(pixels: &Deep) -> Self {
        let (width, height) =
            (usize::saturating_from(pixels.width()), usize::saturating_from(pixels.height()));
        let (quads, _) = pixels.as_raw().as_chunks::<4>();
        let plane = |pick: fn(&[u16; 4]) -> u16| -> Vec<f32> {
            quads.par_iter().map(|p| f32::from(pick(p)) / 65_535.0).collect()
        };
        Self { width, height, rgb: [plane(|p| p[0]), plane(|p| p[1]), plane(|p| p[2])] }
    }

    fn brightness(&self) -> Vec<f32> {
        let [r, g, b] = &self.rgb;
        (r.par_iter().zip(g).zip(b))
            .map(|((&r, &g), &b)| LUMA[2].mul_add(b, LUMA[0].mul_add(r, LUMA[1] * g)))
            .collect()
    }

    fn write(&self, pixels: &mut Deep) {
        let [r, g, b] = &self.rgb;
        let rgb = r.par_iter().zip(g).zip(b);
        pixels.par_chunks_mut(4).zip(rgb).for_each(|(pixel, ((r, g), b))| {
            for (value, &light) in pixel.iter_mut().zip([r, g, b]) {
                *value = level(light);
            }
        });
    }

    const fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
}

fn level(value: f32) -> u16 {
    u16::saturating_from((value.clamp(0.0, 1.0) * 65_535.0).round())
}

/// Noise smoothed away by `amount` from 0 to 100, for a picture `scale`
/// times its full size: smaller pictures have had their noise averaged
/// already, and need less reach.
pub(super) fn denoise(pixels: &mut Deep, amount: u8, scale: f64) {
    if amount == 0 || too_small(pixels) {
        return;
    }
    let strength = f32::from(amount.min(100)) / 100.0;
    let mut planes = Planes::of(pixels);
    let luma = planes.brightness();
    let window = |reach_at_full: f64| Window::new(planes.size(), reach(reach_at_full * scale));
    let noise = MOST_NOISE * strength * f32::nearest_from(scale.min(1.0));
    let smooth = window(NOISE_REACH.0).guide(&luma).smoothed(noise * noise);
    // WHY: the eye sees colour noise more and colour detail less, so it is smoothed more
    let colour = window(NOISE_REACH.1).guide(&luma);
    let [r, _, b] = &planes.rgb;
    let [red, blue] = [r, b].map(|plane| {
        let apart: Vec<f32> = plane.par_iter().zip(&luma).map(|(v, y)| v - y).collect();
        colour.filter(&apart, 4e-4)
    });
    planes.rgb = recombined(&planes, (&luma, &smooth), [&red, &blue], strength);
    planes.write(pixels);
}

/// Red, green and blue again from the smoothed brightness and the colour
/// smoothed by `strength`, green as what the brightness leaves.
#[expect(
    clippy::indexing_slicing,
    reason = "every plane holds one value a pixel, as asserted, and c runs below three"
)]
fn recombined(
    planes: &Planes,
    (luma, smooth): (&[f32], &[f32]),
    [red, blue]: [&[f32]; 2],
    strength: f32,
) -> [Vec<f32>; 3] {
    let [r, _, b] = &planes.rgb;
    let size = luma.len();
    debug_assert!(
        [smooth.len(), red.len(), blue.len(), r.len(), b.len()].iter().all(|&len| len == size),
        "the planes are the same size"
    );
    let rgb: Vec<[f32; 3]> = (0..size)
        .into_par_iter()
        .map(|i| {
            let mixed = |was: f32, now: f32| (now - was).mul_add(strength, was);
            let y = smooth[i];
            let (red, blue) =
                (y + mixed(r[i] - luma[i], red[i]), y + mixed(b[i] - luma[i], blue[i]));
            let green = LUMA[2].mul_add(-blue, LUMA[0].mul_add(-red, y)) / LUMA[1];
            [red, green, blue]
        })
        .collect();
    std::array::from_fn(|c| rgb.iter().map(|p| p[c]).collect())
}

/// The contrast of the middle-sized detail raised by `amount` above
/// nought, lowered below, from -100 to 100.
pub(super) fn clarify(pixels: &mut Deep, amount: i8) {
    if amount == 0 || too_small(pixels) {
        return;
    }
    let strength = f32::from(amount.clamp(-100, 100)) / 100.0;
    let planes = Planes::of(pixels);
    let (size, luma) = (planes.size(), planes.brightness());
    let smooth = Window::new(size, (size.0.max(size.1) / 60).max(2)).guide(&luma).smoothed(0.01);
    pixels.par_chunks_mut(4).zip(luma.par_iter().zip(&smooth)).for_each(|(pixel, (&y, &base))| {
        // WHY: most in the middle tones, so that the ends do not clip
        let lift = strength * (y - base) * 4.0 * y * (1.0 - y);
        for value in pixel.iter_mut().take(3) {
            *value = level(f32::from(*value) / 65_535.0 + lift);
        }
    });
}

/// Haze taken away by `amount` above nought, or added below, from -100 to
/// 100.
pub(super) fn dehaze(pixels: &mut Deep, amount: i8) {
    if amount == 0 || too_small(pixels) {
        return;
    }
    let mut planes = Planes::of(pixels);
    let small = shrunk(&planes);
    let light = sky(&small);
    let strength = f32::from(amount.clamp(-100, 100)) / 100.0;
    if strength < 0.0 {
        for (plane, &sky) in planes.rgb.iter_mut().zip(&light) {
            plane.par_iter_mut().for_each(|v| *v = (sky - *v).mul_add(-strength * 0.5, *v));
        }
    } else {
        let through = transmission(&planes, &small, light, MOST_DEHAZE * strength);
        for (plane, &sky) in planes.rgb.iter_mut().zip(&light) {
            plane.par_iter_mut().zip(&through).for_each(|(v, &t)| {
                *v = (*v - sky) / t.max(LEAST_THROUGH) + sky;
            });
        }
    }
    planes.write(pixels);
}

/// How much light comes through the haze at each pixel: from the darkest
/// colour of each patch of the small copy, each colour over the sky's,
/// spread back to full size along the picture's edges.
fn transmission(planes: &Planes, small: &Planes, light: [f32; 3], strength: f32) -> Vec<f32> {
    let [r, g, b] = &small.rgb;
    let through = |rgb: [f32; 3]| {
        rgb.iter().zip(light).map(|(v, sky)| v / sky.max(1e-3)).fold(f32::MAX, f32::min)
    };
    let darkest: Vec<f32> =
        r.iter().zip(g).zip(b).map(|((&r, &g), &b)| through([r, g, b])).collect();
    let patch = least_around(&darkest, small.size(), HAZE_PATCH);
    let coarse: Vec<f32> = patch.iter().map(|d| strength.mul_add(-d, 1.0)).collect();
    let (size, spread) = (planes.size(), upscaled(&coarse, small.size(), planes.size()));
    let luma = planes.brightness();
    Window::new(size, (size.0.max(size.1) / 100).max(2)).guide(&luma).filter(&spread, 1e-3)
}

/// The light of the sky: the average colour of the haziest thousandth of
/// the small copy, where its darkest colour is lightest.
fn sky(small: &Planes) -> [f32; 3] {
    let [r, g, b] = &small.rgb;
    let darkest: Vec<f32> = r
        .iter()
        .zip(g)
        .zip(b)
        .map(|((&r, &g), &b)| [r, g, b].into_iter().fold(1.0, f32::min))
        .collect();
    let patch = least_around(&darkest, small.size(), HAZE_PATCH);
    let mut order: Vec<(usize, f32)> = patch.into_iter().enumerate().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let haziest: Vec<usize> =
        order.iter().take((order.len() / 1000).max(1)).map(|&(i, _)| i).collect();
    let count = f32::nearest_from(haziest.len());
    [r, g, b].map(|plane| haziest.iter().filter_map(|&i| plane.get(i)).sum::<f32>() / count)
}

/// A copy no more than [`HAZE_SIDE`] across, each pixel the average of
/// the block it covers.
fn shrunk(planes: &Planes) -> Planes {
    let (width, height) = planes.size();
    let step = width.max(height).div_ceil(HAZE_SIDE).max(1);
    let (columns, rows) = (width.div_ceil(step), height.div_ceil(step));
    let plane = |source: &Vec<f32>| -> Vec<f32> {
        (0..columns * rows)
            .into_par_iter()
            .map(|index| {
                let (left, top) = (index % columns * step, index / columns * step);
                let (right, bottom) = ((left + step).min(width), (top + step).min(height));
                let block = (top..bottom)
                    .flat_map(|row| source.iter().skip(row * width + left).take(right - left));
                let count = f32::nearest_from((right - left) * (bottom - top));
                block.sum::<f32>() / count
            })
            .collect()
    };
    let [r, g, b] = &planes.rgb;
    Planes { width: columns, height: rows, rgb: [plane(r), plane(g), plane(b)] }
}

/// Each value the least within `radius` of it.
fn least_around(plane: &[f32], (width, height): (usize, usize), radius: usize) -> Vec<f32> {
    let span = |at: usize, limit: usize| at.saturating_sub(radius)..(at + radius + 1).min(limit);
    let across: Vec<f32> = (0..plane.len())
        .map(|i| {
            let (x, y) = (i % width, i / width);
            span(x, width).filter_map(|k| plane.get(y * width + k)).fold(f32::MAX, |a, &b| a.min(b))
        })
        .collect();
    (0..plane.len())
        .map(|i| {
            let (x, y) = (i % width, i / width);
            span(y, height)
                .filter_map(|k| across.get(k * width + x))
                .fold(f32::MAX, |a, &b| a.min(b))
        })
        .collect()
}

/// A small plane stretched to a bigger size, blending its four nearest
/// values.
fn upscaled(plane: &[f32], from: (usize, usize), to: (usize, usize)) -> Vec<f32> {
    (0..to.0 * to.1)
        .into_par_iter()
        .map(|index| {
            let fx = on_small(index % to.0, from.0, to.0);
            let fy = on_small(index / to.0, from.1, to.1);
            bilinear(plane, from, (fx, fy))
        })
        .collect()
}

/// Where the middle of pixel `index` of a side `big` long falls on a side
/// `small` long, in its pixels.
fn on_small(index: usize, small: usize, big: usize) -> f32 {
    (f32::nearest_from(index) + 0.5)
        .mul_add(f32::nearest_from(small) / f32::nearest_from(big), -0.5)
        .max(0.0)
}

/// A plane's value at a point between its pixels, blended from the four
/// nearest; past an edge, the edge's values carry on.
fn bilinear(plane: &[f32], size: (usize, usize), (fx, fy): (f32, f32)) -> f32 {
    let at = |column: usize, row: usize| {
        let at = row.min(size.1.saturating_sub(1)) * size.0 + column.min(size.0.saturating_sub(1));
        plane.get(at).copied().unwrap_or_default()
    };
    let (column, row) = (usize::saturating_from(fx), usize::saturating_from(fy));
    let (across, down) = (fx.fract(), fy.fract());
    let top = (at(column + 1, row) - at(column, row)).mul_add(across, at(column, row));
    let under = at(column, row + 1);
    let bottom = (at(column + 1, row + 1) - under).mul_add(across, under);
    (bottom - top).mul_add(down, top)
}

/// Squares `radius` from each pixel of a picture of `size`, averaged over.
#[derive(Clone, Copy)]
struct Window {
    size: (usize, usize),
    radius: usize,
}

impl Window {
    const fn new(size: (usize, usize), radius: usize) -> Self {
        Self { size, radius }
    }

    /// The means of `guide` over this window, kept to filter one or more
    /// planes along its edges.
    fn guide(self, guide: &[f32]) -> Guide<'_> {
        let mean = self.mean(guide);
        let squares = self.mean(&product(guide, guide));
        let variance =
            mean.par_iter().zip(&squares).map(|(&m, &square)| m.mul_add(-m, square).max(0.0));
        Guide { window: self, plane: guide, variance: variance.collect(), mean }
    }

    /// Each value the mean of the window around it, as much of it as lies
    /// on the picture: along the rows, then down the columns.
    fn mean(self, plane: &[f32]) -> Vec<f32> {
        let width = self.size.0;
        columns_boxed(&rows_boxed(plane, width, self.radius), width, self.radius)
    }
}

/// The guided filter: a plane averaged over the window around each pixel
/// as far as the guide is flat there. `eps` is the variance of the guide
/// below which it counts as flat.
struct Guide<'a> {
    window: Window,
    plane: &'a [f32],
    mean: Vec<f32>,
    variance: Vec<f32>,
}

impl Guide<'_> {
    /// `input` filtered along the guide's edges.
    fn filter(&self, input: &[f32], eps: f32) -> Vec<f32> {
        let mean_input = self.window.mean(input);
        let mean_product = self.window.mean(&product(self.plane, input));
        let means = (self.mean.par_iter().zip(&self.variance))
            .zip(mean_input.par_iter().zip(&mean_product));
        self.finished(
            means
                .map(|((&mg, &variance), (&mi, &mp))| {
                    let slope = mg.mul_add(-mi, mp) / (variance + eps);
                    (slope, slope.mul_add(-mg, mi))
                })
                .unzip(),
        )
    }

    /// The guide filtered along its own edges, which needs no more means.
    fn smoothed(&self, eps: f32) -> Vec<f32> {
        let means = self.mean.par_iter().zip(&self.variance);
        self.finished(
            means
                .map(|(&mg, &variance)| {
                    let slope = variance / (variance + eps);
                    (slope, slope.mul_add(-mg, mg))
                })
                .unzip(),
        )
    }

    /// The slope and offset of each pixel, averaged, laid on the guide.
    fn finished(&self, (slopes, offsets): (Vec<f32>, Vec<f32>)) -> Vec<f32> {
        let (slopes, offsets) = (self.window.mean(&slopes), self.window.mean(&offsets));
        let laid = slopes.par_iter().zip(&offsets).zip(self.plane);
        laid.map(|((slope, offset), guide)| slope.mul_add(*guide, *offset)).collect()
    }
}

/// Two planes multiplied pixel by pixel.
fn product(one: &[f32], other: &[f32]) -> Vec<f32> {
    one.par_iter().zip(other).map(|(a, b)| a * b).collect()
}

/// Rows worked side by side in [`rows_boxed`].
const LANES: usize = 8;

/// Each row's running mean over `radius` either side. Eight rows are
/// summed side by side, so that each sum need not wait on the last.
fn rows_boxed(plane: &[f32], width: usize, radius: usize) -> Vec<f32> {
    let mut out = vec![0.0; plane.len()];
    let pairs = out.par_chunks_mut(width * LANES).zip(plane.par_chunks(width * LANES));
    pairs.for_each(|(out, rows)| rows_together(rows, width, radius, out));
    out
}

/// Up to [`LANES`] rows of [`rows_boxed`].
#[expect(
    clippy::indexing_slicing,
    reason = "hot box filter: rows and out hold whole rows, as asserted; reads stay in a row"
)]
fn rows_together(rows: &[f32], width: usize, radius: usize, out: &mut [f32]) {
    let count = rows.len() / width;
    debug_assert!(
        width > 0 && count <= LANES && rows.len() == count * width && out.len() == rows.len(),
        "whole rows in and out"
    );
    let mut sums = [0.0_f64; LANES];
    for (sum, row) in sums.iter_mut().zip(rows.chunks_exact(width)) {
        *sum = row.iter().take(radius + 1).map(|&v| f64::from(v)).sum();
    }
    for x in 0..width {
        let (low, high) = (x.saturating_sub(radius), (x + radius).min(width - 1));
        let size = f64::nearest_from(high - low + 1);
        for (lane, sum) in sums.iter_mut().enumerate().take(count) {
            out[lane * width + x] = f32::nearest_from(*sum / size);
            slide(sum, &rows[lane * width..][..width], x, radius);
        }
    }
}

/// Moves a running sum along a row from pixel `x` to the next: the value
/// coming in on the right is added and the one going out on the left taken
/// away.
fn slide(sum: &mut f64, row: &[f32], x: usize, radius: usize) {
    if let Some(&entering) = row.get(x + radius + 1) {
        *sum += f64::from(entering);
    }
    if let Some(&leaving) = x.checked_sub(radius).and_then(|at| row.get(at)) {
        *sum -= f64::from(leaving);
    }
}

/// Each column's running mean over `radius` above and below. Whole rows
/// are added and taken away, so the memory is read in order; bands of
/// rows are worked at once, each starting its own sums.
fn columns_boxed(plane: &[f32], width: usize, radius: usize) -> Vec<f32> {
    let band = (plane.len() / width).div_ceil(4 * rayon::current_num_threads()).max(1);
    let mut out = vec![0.0; plane.len()];
    out.par_chunks_mut(band * width).enumerate().for_each(|(index, out)| {
        column_band(plane, width, radius, index * band, out);
    });
    out
}

/// The rows from `top` of [`columns_boxed`], as many as `out` holds.
fn column_band(plane: &[f32], width: usize, radius: usize, top: usize, out: &mut [f32]) {
    let height = plane.len() / width;
    let row =
        |y: usize| plane.get(y * width..).and_then(|row| row.get(..width)).unwrap_or_default();
    let mut sums = vec![0.0; width];
    for y in top.saturating_sub(radius)..(top + radius + 1).min(height) {
        moved(&mut sums, row(y), true);
    }
    for (y, line) in (top..).zip(out.chunks_mut(width)) {
        let (low, high) = (y.saturating_sub(radius), (y + radius).min(height.saturating_sub(1)));
        let count = f64::nearest_from(high - low + 1);
        for (slot, sum) in line.iter_mut().zip(&sums) {
            *slot = f32::nearest_from(sum / count);
        }
        if y + radius + 1 < height {
            moved(&mut sums, row(y + radius + 1), true);
        }
        if y >= radius {
            moved(&mut sums, row(y - radius), false);
        }
    }
}

/// A row added to running sums, or taken from them.
fn moved(sums: &mut [f64], row: &[f32], add: bool) {
    for (sum, &value) in sums.iter_mut().zip(row) {
        if add {
            *sum += f64::from(value);
        } else {
            *sum -= f64::from(value);
        }
    }
}

/// Whether a picture is too thin to filter.
fn too_small(pixels: &Deep) -> bool {
    pixels.width() < 2 || pixels.height() < 2
}

/// A reach in pixels, at least one.
fn reach(pixels: f64) -> usize {
    usize::saturating_from(pixels.round().clamp(1.0, 4096.0))
}

#[cfg(test)]
mod tests;
