//! Blending pictures at every scale of a Laplacian pyramid (Burt and
//! Adelson, 1983).
//!
//! Each picture's detail is blended by its weights blurred to that scale,
//! so fine detail changes over at once and broad light gently, and where
//! one picture gives way to another does not show.

use rayon::prelude::*;

use sin_cast::nearest_short;
use sin_output::made::Deep;

/// A pyramid stops once its shorter side is no longer than this.
const SMALLEST: u32 = 8;
/// The most scales in a pyramid.
const MOST_SCALES: usize = 16;
/// The blur of a pyramid, as weights of the samples two before to two after.
const BLUR: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

/// One channel of a picture, or its weights.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plane {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) values: Vec<f32>,
}

/// The blend so far: at each scale, the weighed sum of each channel's
/// detail, and the sum of the weights.
pub(crate) struct Blend {
    width: u32,
    height: u32,
    sums: [Vec<Plane>; 3],
    weights: Vec<Plane>,
}

impl Blend {
    /// A blend of `scales` scales, each half the size of the one before.
    pub(crate) fn new(width: u32, height: u32, scales: usize) -> Self {
        let mut sizes = vec![(width, height)];
        while sizes.len() < scales.max(1) {
            let Some(&(width, height)) = sizes.last() else { break };
            sizes.push((width.div_ceil(2), height.div_ceil(2)));
        }
        let blank: Vec<Plane> =
            sizes.iter().map(|&(width, height)| Plane::zero(width, height)).collect();
        Self { width, height, sums: [blank.clone(), blank.clone(), blank.clone()], weights: blank }
    }

    pub(crate) const fn scales(&self) -> usize {
        self.weights.len()
    }

    pub(crate) const fn width(&self) -> u32 {
        self.width
    }

    pub(crate) const fn height(&self) -> u32 {
        self.height
    }

    /// Adds a picture's channels, weighed pixel by pixel, with its top left
    /// corner at `corner`. The corner must be a multiple of the size of the
    /// coarsest scale's pixels, so that it falls on a pixel at every scale.
    pub(crate) fn add(&mut self, channels: [Plane; 3], weight: Plane, corner: (u32, u32)) {
        let weights = gaussian(weight, self.scales());
        for (sums, channel) in self.sums.iter_mut().zip(channels) {
            let details = laplacian(channel, weights.len());
            let sums = sums.iter_mut().zip(details).zip(&weights).enumerate();
            sums.for_each(|(scale, ((sum, detail), weight))| {
                sum.add_at(shrunk(corner, scale), &detail, Some(weight));
            });
        }
        for (scale, (total, weight)) in self.weights.iter_mut().zip(&weights).enumerate() {
            total.add_at(shrunk(corner, scale), weight, None);
        }
    }

    /// The blended picture.
    pub(crate) fn finish(self) -> Deep {
        let weights = self.weights;
        let channels = self.sums.map(|sums| {
            collapse(
                sums.into_iter().zip(&weights).map(|(sum, weight)| sum.divided(weight)).collect(),
            )
        });
        joined((self.width, self.height), channels)
    }
}

/// A picture of three channels from 0 to 1.
fn joined((width, height): (u32, u32), [red, green, blue]: [Plane; 3]) -> Deep {
    let mut picture = Deep::new(width, height);
    let row = red.row();
    let lines = red.values.par_chunks(row).zip(green.values.par_chunks(row));
    let lines = lines.zip(blue.values.par_chunks(row)).zip(picture.par_chunks_mut(3 * row));
    lines.for_each(|(((red, green), blue), line)| {
        let lights = red.iter().zip(green).zip(blue);
        for (pixel, ((red, green), blue)) in line.as_chunks_mut().0.iter_mut().zip(lights) {
            *pixel = [sample(*red), sample(*green), sample(*blue)];
        }
    });
    picture
}

/// `corner` at the given scale.
fn shrunk((x, y): (u32, u32), scale: usize) -> (u32, u32) {
    let scale = u32::try_from(scale).unwrap_or(31).min(31);
    (x >> scale, y >> scale)
}

/// How many scales a pyramid of a picture this size has: halving until
/// the shorter side is no longer than [`SMALLEST`].
pub(crate) fn depth(mut width: u32, mut height: u32) -> usize {
    let mut scales = 1;
    while width.min(height) > SMALLEST && scales < MOST_SCALES {
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
        scales += 1;
    }
    scales
}

/// The picture's three channels, from 0 to 1, in the window at `corner`.
pub(crate) fn channels(picture: &Deep, corner: (u32, u32), size: (u32, u32)) -> [Plane; 3] {
    let whole = |side: u32| usize::try_from(side).unwrap_or(0);
    let row = 3 * whole(picture.width());
    [0, 1, 2].map(|channel| {
        Plane::by_lines(size, |down, out| {
            let start = (whole(corner.1) + down) * row + 3 * whole(corner.0) + channel;
            let levels = picture.as_raw().get(start..).unwrap_or_default().iter().step_by(3);
            let slots = out.iter_mut().zip(levels);
            slots.for_each(|(slot, level)| *slot = f32::from(*level) / f32::from(u16::MAX));
        })
    })
}

/// The plane and each smaller scale of it, blurred and halved.
fn gaussian(plane: Plane, scales: usize) -> Vec<Plane> {
    let mut pyramid = vec![plane];
    while pyramid.len() < scales {
        let smaller = pyramid.last().map(Plane::reduced);
        pyramid.extend(smaller);
    }
    pyramid
}

/// The plane's detail at each scale, and what is left at the smallest.
fn laplacian(plane: Plane, scales: usize) -> Vec<Plane> {
    let gaussian = gaussian(plane, scales);
    let mut details: Vec<Plane> = (gaussian.iter().zip(gaussian.iter().skip(1)))
        .map(|(fine, coarse)| fine.less(&coarse.expanded(fine.width, fine.height)))
        .collect();
    details.extend(gaussian.last().cloned());
    details
}

/// The plane a Laplacian pyramid was made from.
fn collapse(mut details: Vec<Plane>) -> Plane {
    let mut plane = details.pop().unwrap_or_else(|| Plane::zero(1, 1));
    while let Some(detail) = details.pop() {
        plane = detail.plus(&plane.expanded(detail.width, detail.height));
    }
    plane
}

/// A 16-bit sample of a value from 0 to 1.
pub(crate) fn sample(value: f32) -> u16 {
    nearest_short(value * f32::from(u16::MAX))
}

impl Plane {
    pub(crate) fn zero(width: u32, height: u32) -> Self {
        Self::filled(width, height, 0.0)
    }

    pub(crate) fn filled(width: u32, height: u32, value: f32) -> Self {
        let length = usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(0);
        Self { width, height, values: vec![value; length] }
    }

    fn row(&self) -> usize {
        usize::try_from(self.width).unwrap_or(0).max(1)
    }

    /// Line `y`, the edge's beyond the plane.
    pub(crate) fn line(&self, y: isize) -> &[f32] {
        let last = usize::try_from(self.height).unwrap_or(0).saturating_sub(1);
        let start = usize::try_from(y).unwrap_or(0).min(last) * self.row();
        self.values.get(start..start + self.row()).unwrap_or_default()
    }

    /// The value at `(x, y)`, the edge's beyond the plane.
    pub(crate) fn at(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, i64::from(self.width) - 1);
        let y = y.clamp(0, i64::from(self.height) - 1);
        let at = usize::try_from(y * i64::from(self.width) + x).unwrap_or(0);
        self.values.get(at).copied().unwrap_or_default()
    }

    /// The column and row of the value at `at`.
    pub(crate) fn place(&self, at: usize) -> (i64, i64) {
        let row = self.row();
        (i64::try_from(at % row).unwrap_or(0), i64::try_from(at / row).unwrap_or(0))
    }

    /// Blurred across and down.
    pub(crate) fn blurred(&self) -> Self {
        let size = (self.width, self.height);
        let across = Self::by_lines(size, |y, out| smoothed(self.line(y.cast_signed()), out));
        Self::by_lines(size, |y, out| across.down(y.cast_signed(), out))
    }

    /// A line blurred down.
    fn down(&self, y: isize, out: &mut [f32]) {
        let [first, second, middle, fourth, last] =
            [y - 2, y - 1, y, y + 1, y + 2].map(|y| self.line(y));
        let lines = first.iter().zip(second).zip(middle).zip(fourth).zip(last);
        for (value, ((((a, b), c), d), e)) in out.iter_mut().zip(lines) {
            *value = weighed([*a, *b, *c, *d, *e]);
        }
    }

    /// Blurred and halved.
    fn reduced(&self) -> Self {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let across = Self::by_lines((width, self.height), |y, out| {
            halved(self.line(y.cast_signed()), out);
        });
        Self::by_lines((width, height), |y, out| across.down(2 * y.cast_signed(), out))
    }

    /// Doubled to `width` by `height` and blurred, as a pyramid expands.
    fn expanded(&self, width: u32, height: u32) -> Self {
        let across = Self::by_lines((width, self.height), |y, out| {
            doubled(self.line(y.cast_signed()), out);
        });
        Self::by_lines((width, height), |y, out| {
            let half = (y / 2).cast_signed();
            let near = [half - 1, half, half + 1].map(|y| across.line(y));
            // WHY: one loop for each, not one that calls either, so that many values are worked out at once
            if y % 2 == 0 { joined_by(near, out, on) } else { joined_by(near, out, after) }
        })
    }

    /// A plane whose lines `fill` fills in, on every core.
    pub(crate) fn by_lines(
        (width, height): (u32, u32),
        fill: impl Fn(usize, &mut [f32]) + Sync,
    ) -> Self {
        let mut plane = Self::zero(width, height);
        let row = plane.row();
        plane.values.par_chunks_mut(row).enumerate().for_each(|(y, line)| fill(y, line));
        plane
    }

    fn zip_with(&self, other: &Self, op: impl Fn(f32, f32) -> f32 + Sync) -> Self {
        Self::by_lines((self.width, self.height), |y, out| {
            let y = y.cast_signed();
            let both = self.line(y).iter().zip(other.line(y));
            out.iter_mut().zip(both).for_each(|(slot, (&a, &b))| *slot = op(a, b));
        })
    }

    fn less(&self, other: &Self) -> Self {
        self.zip_with(other, |a, b| a - b)
    }

    fn plus(&self, other: &Self) -> Self {
        self.zip_with(other, |a, b| a + b)
    }

    /// Each value over the weight there, or nought where nothing weighs.
    fn divided(&self, weights: &Self) -> Self {
        self.zip_with(weights, |value, weight| if weight > 0.0 { value / weight } else { 0.0 })
    }

    /// Adds each value, times its weight if there are weights, the planes'
    /// top left corner at `corner` of this one; what falls outside is left
    /// out.
    fn add_at(&mut self, (x, y): (u32, u32), values: &Self, weights: Option<&Self>) {
        let row = self.row();
        let left = usize::try_from(x).unwrap_or(usize::MAX);
        let lines = self.values.par_chunks_mut(row).skip(usize::try_from(y).unwrap_or(usize::MAX));
        lines.zip(values.values.par_chunks(values.row())).enumerate().for_each(
            |(down, (line, values))| {
                let sums = line.get_mut(left..).unwrap_or_default().iter_mut().zip(values);
                if let Some(weights) = weights {
                    let weights = weights.line(down.cast_signed());
                    sums.zip(weights).for_each(|((sum, value), weight)| *sum += value * weight);
                } else {
                    sums.for_each(|(sum, value)| *sum += value);
                }
            },
        );
    }
}

/// A line blurred and halved, its ends carried on.
fn halved(line: &[f32], out: &mut [f32]) {
    let pairs = line.as_chunks::<2>().0;
    let inside = out.iter_mut().skip(1).zip(pairs.array_windows());
    inside.for_each(|(value, [[a, b], [c, d], [e, _]])| *value = weighed([*a, *b, *c, *d, *e]));
    for x in (0..out.len().min(1)).chain(pairs.len().saturating_sub(1)..out.len()) {
        let near = around(line, 2 * x);
        out.get_mut(x).into_iter().for_each(|value| *value = weighed(near));
    }
}

/// A line blurred, its ends carried on.
fn smoothed(line: &[f32], out: &mut [f32]) {
    let inside = out.iter_mut().skip(2).zip(line.array_windows());
    inside.for_each(|(value, near)| *value = weighed(*near));
    for x in (0..out.len().min(2)).chain(out.len().saturating_sub(2)..out.len()) {
        let near = around(line, x);
        out.get_mut(x).into_iter().for_each(|value| *value = weighed(near));
    }
}

/// The values from two before `x` to two after it, the ends' beyond them.
fn around(line: &[f32], x: usize) -> [f32; 5] {
    let last = line.len().saturating_sub(1);
    [-2, -1, 0, 1, 2].map(|step| {
        let at = x.saturating_add_signed(step).min(last);
        line.get(at).copied().unwrap_or_default()
    })
}

/// Five values weighed as [`BLUR`] says.
#[inline]
fn weighed(near: [f32; 5]) -> f32 {
    BLUR.iter().zip(near).fold(0.0, |sum, (weight, value)| sum + weight * value)
}

/// A line made twice as long, its ends carried on.
fn doubled(line: &[f32], out: &mut [f32]) {
    let inside = out.as_chunks_mut::<2>().0.iter_mut().skip(1).zip(line.array_windows());
    inside.for_each(|(two, near)| *two = [on(*near), after(*near)]);
    let (first, last) = (line.first().copied(), line.last().copied());
    let ends = [(0, first), (line.len().saturating_sub(1), last)];
    for (at, end) in ends {
        let near = |at: usize| line.get(at).copied().or(end).unwrap_or_default();
        let before = at.checked_sub(1).map_or_else(|| near(0), near);
        let near = [before, near(at), near(at + 1)];
        let two = out.get_mut(2 * at..).unwrap_or_default().iter_mut();
        two.zip([on(near), after(near)]).for_each(|(slot, value)| *slot = value);
    }
}

/// Three lines made one, their values at each place joined by `join`.
fn joined_by([before, here, next]: [&[f32]; 3], out: &mut [f32], join: impl Fn([f32; 3]) -> f32) {
    let near = before.iter().zip(here).zip(next);
    out.iter_mut()
        .zip(near)
        .for_each(|(slot, ((before, here), next))| *slot = join([*before, *here, *next]));
}

/// The value on the second of three, on a line twice as long.
#[inline]
fn on([before, here, next]: [f32; 3]) -> f32 {
    6.0_f32.mul_add(here, before + next) / 8.0
}

/// The value between the second of three and the third.
#[inline]
const fn after([_, here, next]: [f32; 3]) -> f32 {
    f32::midpoint(here, next)
}

#[cfg(test)]
mod tests;
