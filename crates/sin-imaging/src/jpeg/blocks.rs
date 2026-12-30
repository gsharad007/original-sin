//! Squares of eight by eight pixels turned into frequencies, and those
//! into what is left to write.

use sin_cast::nearest_whole;

use super::tokens::Tokens;

/// The order frequencies are written in, from the slowest to the fastest,
/// as places on a square read row by row.
#[rustfmt::skip]
pub(super) const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5,
    12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Pixels whose first three values are red, green and blue, and how many
/// lie on a row.
pub(super) struct Raster<'a, const N: usize> {
    pub(super) pixels: &'a [[u8; N]],
    pub(super) width: usize,
}

/// Eight rows of eight values.
type Square = [[f32; 8]; 8];

/// How pixels become frequencies, each divided by its step.
pub(super) struct Scales {
    /// The eight cosine waves, each a row, and the same each a column.
    down: Square,
    across: Square,
    /// One over the steps, as a square of frequencies has them.
    shares: [[f32; 64]; 2],
}

impl Scales {
    /// For these steps, in the order they are written.
    pub(super) fn new(steps: &[[u8; 64]; 2]) -> Self {
        let eight = [0, 1, 2, 3, 4, 5, 6, 7];
        let down = eight.map(|speed| eight.map(|at| wave(speed, at)));
        let across = eight.map(|at| eight.map(|speed| wave(speed, at)));
        Self { down, across, shares: steps.map(shares) }
    }

    /// What is written of a band of pixels.
    pub(super) fn tokens<const N: usize>(&self, band: &Raster<'_, N>) -> Tokens {
        let across = band.width.div_ceil(8);
        let mut tokens = Tokens::with_room_for(band.pixels.len());
        let mut planes = [const { Vec::new() }; 3];
        for rows in band.pixels.chunks(8 * band.width) {
            separated(rows, band.width, &mut planes);
            (0..across).for_each(|column| self.square(&planes, (column, across), &mut tokens));
        }
        tokens
    }

    /// Writes one square of the three planes, `across` squares wide.
    fn square(
        &self,
        planes: &[Vec<f32>; 3],
        (column, across): (usize, usize),
        tokens: &mut Tokens,
    ) {
        let [light, colour] = &self.shares;
        for (part, (plane, shares)) in planes.iter().zip([light, colour, colour]).enumerate() {
            let square = cut(plane.chunks(8 * across), column);
            let waves = product(&self.down, &product(&square, &self.across));
            tokens.add(part, &levels(&waves, shares));
        }
    }
}

/// The square of eight rows in this column of squares.
#[inline]
fn cut<'a>(rows: impl Iterator<Item = &'a [f32]>, column: usize) -> Square {
    let mut square = [[0.0; 8]; 8];
    for (line, row) in square.iter_mut().zip(rows) {
        let eight = row.get(8 * column..).and_then(|row| row.first_chunk());
        *line = eight.copied().unwrap_or_default();
    }
    square
}

/// One of the eight cosine waves at one of eight places.
fn wave(speed: u8, at: u8) -> f32 {
    let height = if speed == 0 { 0.125_f32.sqrt() } else { 0.5 };
    let turn = f32::from(2 * at + 1) * f32::from(speed) * std::f32::consts::PI / 16.0;
    height * turn.cos()
}

/// One over each step, as a square of frequencies has them.
fn shares(steps: [u8; 64]) -> [f32; 64] {
    std::array::from_fn(|place| {
        let step = ZIGZAG.iter().zip(steps).find(|(at, _)| **at == place);
        step.map_or(0.0, |(_, step)| 1.0 / f32::from(step))
    })
}

/// Each row of `one` as weights for the rows of `other`, added up.
#[inline]
fn product(one: &Square, other: &Square) -> Square {
    // WHY: an array's own map is called for every row and not worked into the loop round it
    let mut out = [[0.0; 8]; 8];
    for (slot, weights) in out.iter_mut().zip(one) {
        *slot = weighed(weights, other);
    }
    out
}

/// The rows of a square added up, each multiplied by its weight.
#[inline]
fn weighed(weights: &[f32; 8], rows: &Square) -> [f32; 8] {
    let mut sums = [0.0; 8];
    for (line, weight) in rows.iter().zip(weights) {
        sums.iter_mut().zip(line).for_each(|(sum, value)| *sum = value.mul_add(*weight, *sum));
    }
    sums
}

/// Each frequency as a whole number of its steps, in the order written.
#[inline]
fn levels(waves: &Square, shares: &[f32; 64]) -> [i32; 64] {
    let mut whole = [0; 64];
    for ((slot, wave), share) in whole.iter_mut().zip(waves.as_flattened()).zip(shares) {
        // WHY: the files hold no more than ten bits of a frequency
        *slot = nearest_whole((wave * share).clamp(-1023.0, 1023.0));
    }
    ordered(&whole)
}

/// The values of a square in the order they are written.
#[inline]
fn ordered(whole: &[i32; 64]) -> [i32; 64] {
    let mut ordered = [0; 64];
    for (slot, at) in ordered.iter_mut().zip(ZIGZAG) {
        *slot = whole.get(at % 64).copied().unwrap_or_default();
    }
    ordered
}

/// Eight rows of pixels as brightness, blue and red about nought, as many
/// whole squares as hold them; the last pixels carry on past the edges.
fn separated<const N: usize>(rows: &[[u8; N]], width: usize, planes: &mut [Vec<f32>; 3]) {
    let padded = width.next_multiple_of(8);
    for plane in planes.iter_mut() {
        plane.resize(8 * padded, 0.0);
    }
    let last = rows.chunks(width).next_back().unwrap_or_default();
    let rows = rows.chunks(width).chain(std::iter::repeat(last));
    let [lights, blues, reds] = planes.each_mut().map(|plane| plane.chunks_mut(padded));
    for (((lights, blues), reds), row) in lights.zip(blues).zip(reds).zip(rows) {
        let slots = lights.iter_mut().zip(blues.iter_mut()).zip(reds.iter_mut());
        for (((light, blue), red), pixel) in slots.zip(row) {
            [*light, *blue, *red] = luminance(pixel);
        }
        for line in [lights, blues, reds] {
            let (inside, beyond) = line.split_at_mut(width);
            beyond.fill(inside.last().copied().unwrap_or_default());
        }
    }
}

/// A colour as its brightness, less half of the most, and how blue and how
/// red it is.
#[inline]
fn luminance<const N: usize>(pixel: &[u8; N]) -> [f32; 3] {
    let level = |channel: usize| f32::from(pixel.get(channel).copied().unwrap_or_default());
    let (red, green, blue) = (level(0), level(1), level(2));
    let light = 0.114_f32.mul_add(blue, 0.299_f32.mul_add(red, 0.587 * green));
    [light - 128.0, (blue - light) / 1.772, (red - light) / 1.402]
}
