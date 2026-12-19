//! A DNG's sensor data: the directory that holds it, its samples unpacked
//! or decompressed, and each turned into light from nought to one.

use rayon::prelude::*;

use super::ljpeg;
use super::tiff::{Ifd, Order};
use sin_cast::{NearestFrom, SaturatingFrom};

/// No sensor may have more pixels than this: a 200-megapixel back.
const MOST_PIXELS: usize = 200_000_000;

const WIDTH: u16 = 256;
const HEIGHT: u16 = 257;
const BITS: u16 = 258;
const COMPRESSION: u16 = 259;
const PHOTOMETRIC: u16 = 262;
const STRIP_OFFSETS: u16 = 273;
const SAMPLES: u16 = 277;
const ROWS_PER_STRIP: u16 = 278;
const STRIP_BYTES: u16 = 279;
const TILE_WIDTH: u16 = 322;
const TILE_LENGTH: u16 = 323;
const TILE_OFFSETS: u16 = 324;
const TILE_BYTES: u16 = 325;
const NEW_SUBFILE: u16 = 254;
const CFA_REPEAT: u16 = 33421;
const CFA_PATTERN: u16 = 33422;
const LINEARIZATION: u16 = 50712;
const BLACK_REPEAT: u16 = 50713;
const BLACK_LEVEL: u16 = 50714;
const WHITE_LEVEL: u16 = 50717;
const ACTIVE_AREA: u16 = 50829;
pub(super) const CROP_ORIGIN: u16 = 50719;
pub(super) const CROP_SIZE: u16 = 50720;

const CFA: u64 = 32803;
const LINEAR_RAW: u64 = 34892;

/// How the sensor's colours lie, for one sample per pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// A 2 by 2 colour filter: the colour (0 red, 1 green, 2 blue) of
    /// each place, row by row.
    Bayer([[u8; 2]; 2]),
    /// Three colours at every pixel.
    Linear,
}

/// The sensor's active area, each sample as light from nought to one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sensor {
    pub width: usize,
    pub height: usize,
    pub layout: Layout,
    pub light: Vec<f32>,
}

/// A camera's own raw data: one reading a pixel through a 2 by 2 colour
/// filter, row by row, as the sensor gave them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Readings {
    pub width: usize,
    pub height: usize,
    pub pattern: [[u8; 2]; 2],
    pub samples: Vec<u16>,
}

/// The colour of the filter at `x`, `y`: the pattern repeats every two
/// places across and down.
pub(super) const fn filter(pattern: [[u8; 2]; 2], x: usize, y: usize) -> u8 {
    let [even, odd] = pattern;
    let [left, right] = if y.is_multiple_of(2) { even } else { odd };
    if x.is_multiple_of(2) { left } else { right }
}

impl Readings {
    /// Readings of `width` by `height`, if there are that many and the
    /// sensor is no bigger than the largest read here.
    pub(super) fn new(
        (width, height): (usize, usize),
        pattern: [[u8; 2]; 2],
        samples: Vec<u16>,
    ) -> Option<Self> {
        let fits = width >= 2 && height >= 2 && width.checked_mul(height)? <= MOST_PIXELS;
        let colours = pattern.as_flattened().iter().all(|&colour| colour <= 2);
        (fits && colours && samples.len() == width * height).then_some(Self {
            width,
            height,
            pattern,
            samples,
        })
    }

    /// The part from `left`, `top`, of `width` by `height`, with the
    /// filter pattern as it falls there.
    pub(super) fn cropped(
        self,
        (left, top): (usize, usize),
        (width, height): (usize, usize),
    ) -> Option<Self> {
        let fits =
            left.checked_add(width)? <= self.width && top.checked_add(height)? <= self.height;
        if !fits || width < 2 || height < 2 {
            return None;
        }
        if (left, top, width, height) == (0, 0, self.width, self.height) {
            return Some(self);
        }
        let pattern = std::array::from_fn(|y| {
            std::array::from_fn(|x| filter(self.pattern, x + left, y + top))
        });
        let samples = (top..top + height)
            .flat_map(|y| self.samples.iter().skip(y * self.width + left).take(width).copied())
            .collect();
        Some(Self { width, height, pattern, samples })
    }

    /// Each reading as light: less the black of its colour, over the range
    /// up to white, from nought to one.
    pub(super) fn sensor(self, black: [f32; 3], white: f32) -> Sensor {
        let Self { width, height, pattern, samples } = self;
        let light = samples
            .par_chunks(width)
            .enumerate()
            .flat_map_iter(|(y, row)| {
                row.iter().enumerate().map(move |(x, &value)| {
                    let colour = usize::from(filter(pattern, x, y));
                    let black = black.get(colour).copied().unwrap_or_default();
                    ((f32::from(value) - black) / (white - black).max(1.0)).clamp(0.0, 1.0)
                })
            })
            .collect();
        Sensor { width, height, layout: Layout::Bayer(pattern), light }
    }

    /// The reading at which the sensor is full. Where light filled it, the
    /// readings pile up at the top, many at one value and few just below;
    /// else it is the most `bits` can hold. A stuck pixel or a few is no
    /// pile.
    pub(super) fn white(&self, bits: u32) -> f32 {
        let full = (1_u32 << bits.min(16)) - 1;
        let counts = self.counts();
        let piles = counts.iter().filter_map(|counts| {
            let pixels: u64 = counts.iter().map(|&count| u64::from(count)).sum();
            let top = counts.iter().rposition(|&count| count >= 4)?;
            let window = |end: usize| -> u64 {
                let near = counts.get(end.saturating_sub(16)..=end).unwrap_or_default();
                near.iter().map(|&count| u64::from(count)).sum()
            };
            let (pile, below) = (window(top), window(top.saturating_sub(17)));
            (pile >= 16 && pile * 10_000 >= pixels && pile >= below * 4).then_some(top)
        });
        piles.min().map_or_else(|| f32::nearest_from(full), f32::nearest_from)
    }

    /// `counts` with the readings of `rows` added, the first of them row `top`.
    fn tallied(&self, mut counts: [Vec<u32>; 3], top: usize, rows: &[u16]) -> [Vec<u32>; 3] {
        for (index, &value) in rows.iter().enumerate() {
            let (x, y) = (index % self.width, top + index / self.width);
            let colour = usize::from(filter(self.pattern, x, y));
            let slot = counts.get_mut(colour).and_then(|c| c.get_mut(usize::from(value)));
            if let Some(count) = slot {
                *count += 1;
            }
        }
        counts
    }

    /// How many readings of each colour there are at each value.
    fn counts(&self) -> [Vec<u32>; 3] {
        let empty = || std::array::from_fn(|_| vec![0_u32; 1 << 16]);
        self.samples
            .par_chunks(self.width * 64)
            .enumerate()
            .fold(empty, |counts, (block, rows)| self.tallied(counts, block * 64, rows))
            .reduce(empty, |mut a, b| {
                for (a, b) in a.iter_mut().zip(b) {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                }
                a
            })
    }
}

/// The directory holding the full-size sensor data.
pub(super) fn raw_directory<'a, 'b>(directories: &'b [Ifd<'a>]) -> Option<&'b Ifd<'a>> {
    let sensor = |ifd: &&Ifd<'a>| {
        let kind = ifd.number_at(PHOTOMETRIC, 0);
        ifd.number_at(NEW_SUBFILE, 0).unwrap_or(0) == 0 && matches!(kind, Some(CFA | LINEAR_RAW))
    };
    directories.iter().find(sensor)
}

/// The main directory, the sensor's, and the sensor's width and height.
pub(super) fn main_and_raw<'a, 'b>(
    found: &'b [Ifd<'a>],
) -> Option<(&'b Ifd<'a>, &'b Ifd<'a>, (usize, usize))> {
    let raw = raw_directory(found)?;
    Some((found.first()?, raw, shape_of(raw)?))
}

/// The width and height a directory gives its image.
pub(super) fn shape_of(raw: &Ifd<'_>) -> Option<(usize, usize)> {
    let size = |tag: u16| usize::try_from(raw.number_at(tag, 0)?).ok();
    Some((size(256)?, size(257)?))
}

/// The sensor data of the directory, read from the file.
pub(super) fn read(file: &[u8], order: Order, ifd: &Ifd<'_>) -> Option<Sensor> {
    let shape = Shape::of(ifd)?;
    let layout = layout(ifd, shape.samples)?;
    let levels = Levels::of(ifd, shape.samples)?;
    let pieces = pieces(file, ifd, &shape)?;
    let samples = samples(ifd.number_at(COMPRESSION, 0)?, (order, &pieces), &shape)?;
    let (samples, shape) = active(ifd, samples, shape);
    let light = levels.light(&samples, &shape);
    Some(Sensor { width: shape.width, height: shape.height, layout, light })
}

/// The samples, decoded as the compression says.
fn samples(
    compression: u64,
    (order, pieces): (Order, &[Piece<'_>]),
    shape: &Shape,
) -> Option<Vec<u16>> {
    let stored_bits = pieces.iter().map(|piece| piece.bytes.len()).sum::<usize>().saturating_mul(8);
    let count = shape.row() * shape.height;
    // WHY: a file claiming more samples than its data could hold is refused before room is made
    match compression {
        1 if stored_bits >= count * usize::saturating_from(shape.bits) => {
            Some(uncompressed(order, pieces, shape))
        }
        7 if stored_bits >= count => lossless(pieces, shape),
        _ => None,
    }
}

/// The size of the data and how it is laid out in the file.
#[derive(Clone, Copy, Debug)]
struct Shape {
    width: usize,
    height: usize,
    samples: usize,
    bits: u32,
}

impl Shape {
    fn of(ifd: &Ifd<'_>) -> Option<Self> {
        let number = |tag: u16| ifd.number_at(tag, 0);
        let width = usize::try_from(number(WIDTH)?).ok()?;
        let height = usize::try_from(number(HEIGHT)?).ok()?;
        let samples = usize::try_from(number(SAMPLES).unwrap_or(1)).ok()?;
        let bits = u32::try_from(number(BITS).unwrap_or(16)).ok()?;
        Some(Self { width, height, samples, bits }).filter(Self::is_sound)
    }

    /// Whether this reader takes the shape: some pixels but not too many,
    /// one or three samples each, of 8 to 16 bits.
    fn is_sound(&self) -> bool {
        let pixels = self.width.checked_mul(self.height);
        self.width > 0
            && self.height > 0
            && pixels.is_some_and(|pixels| pixels <= MOST_PIXELS)
            && matches!(self.samples, 1 | 3)
            && (8..=16).contains(&self.bits)
    }

    const fn row(&self) -> usize {
        self.width * self.samples
    }
}

/// One tile or strip: where it sits in the picture, its size in pixels
/// and its bytes.
struct Piece<'f> {
    left: usize,
    top: usize,
    wide: usize,
    long: usize,
    bytes: &'f [u8],
}

/// The pieces the data is stored in, tiles or strips.
fn pieces<'f>(file: &'f [u8], ifd: &Ifd<'_>, shape: &Shape) -> Option<Vec<Piece<'f>>> {
    let bytes_of = |offset: u64, count: u64| {
        let start = usize::try_from(offset).ok()?;
        file.get(start..start.checked_add(usize::try_from(count).ok()?)?)
    };
    let (wide, long, offsets, counts) = grid(ifd, shape)?;
    let across = shape.width.div_ceil(wide);
    let places = ifd.numbers(offsets)?.into_iter().zip(ifd.numbers(counts)?).enumerate();
    places
        .map(|(index, (offset, count))| {
            let (left, top) = (index % across * wide, index / across * long);
            Some(Piece { left, top, wide, long, bytes: bytes_of(offset, count)? })
        })
        .collect()
}

/// The size of each piece, and the tags that say where pieces are and
/// how many bytes each has.
fn grid(ifd: &Ifd<'_>, shape: &Shape) -> Option<(usize, usize, u16, u16)> {
    if ifd.has(TILE_OFFSETS) {
        let size = |tag: u16| usize::try_from(ifd.number_at(tag, 0)?).ok().map(|v| v.max(1));
        return Some((size(TILE_WIDTH)?, size(TILE_LENGTH)?, TILE_OFFSETS, TILE_BYTES));
    }
    let rows = ifd.number_at(ROWS_PER_STRIP, 0).and_then(|rows| usize::try_from(rows).ok());
    Some((
        shape.width,
        rows.unwrap_or(usize::MAX).clamp(1, shape.height),
        STRIP_OFFSETS,
        STRIP_BYTES,
    ))
}

/// Samples stored as they are: a byte, two bytes in the file's order,
/// or packed most significant bit first, each row starting on a byte.
fn uncompressed(order: Order, pieces: &[Piece<'_>], shape: &Shape) -> Vec<u16> {
    let mut out = vec![0_u16; shape.row() * shape.height];
    for piece in pieces {
        let row_bytes =
            (piece.wide * shape.samples * usize::saturating_from(shape.bits)).div_ceil(8);
        let count = piece.wide.min(shape.width.saturating_sub(piece.left)) * shape.samples;
        for y in 0..piece.long.min(shape.height.saturating_sub(piece.top)) {
            let Some(row) = piece.bytes.get(y * row_bytes..(y + 1) * row_bytes) else { break };
            let target = (piece.top + y) * shape.row() + piece.left * shape.samples;
            for (index, slot) in out.iter_mut().skip(target).take(count).enumerate() {
                *slot = unpack(row, order, shape.bits, index);
            }
        }
    }
    out
}

/// The sample at `index` in a row of `bits`-bit samples.
fn unpack(row: &[u8], order: Order, bits: u32, index: usize) -> u16 {
    match bits {
        8 => row.get(index).map_or(0, |&byte| u16::from(byte)),
        16 => order.u16(row, index * 2).unwrap_or(0),
        _ => {
            let start = index * usize::saturating_from(bits);
            (0..usize::saturating_from(bits)).fold(0, |value, bit| {
                let at = start + bit;
                let set = row.get(at / 8).is_some_and(|byte| byte >> (7 - at % 8) & 1 == 1);
                (value << 1) | u16::from(set)
            })
        }
    }
}

/// Samples packed as lossless JPEG, one stream per tile or strip, whose
/// samples fill the piece row by row. The pieces are decoded side by side.
fn lossless(pieces: &[Piece<'_>], shape: &Shape) -> Option<Vec<u16>> {
    let decoded: Vec<ljpeg::Decoded> =
        pieces.par_iter().map(|piece| ljpeg::decode(piece.bytes)).collect::<Option<_>>()?;
    let mut out = vec![0_u16; shape.row() * shape.height];
    for (piece, decoded) in pieces.iter().zip(decoded) {
        let count = piece.wide.min(shape.width.saturating_sub(piece.left)) * shape.samples;
        let rows = decoded.samples.chunks(piece.wide * shape.samples);
        for (y, row) in
            rows.take(piece.long.min(shape.height.saturating_sub(piece.top))).enumerate()
        {
            let target = (piece.top + y) * shape.row() + piece.left * shape.samples;
            let count = count.min(row.len());
            if let (Some(to), Some(from)) = (out.get_mut(target..target + count), row.get(..count))
            {
                to.copy_from_slice(from);
            }
        }
    }
    Some(out)
}

/// The colour filter, which must repeat every 2 by 2 pixels.
fn layout(ifd: &Ifd<'_>, samples: usize) -> Option<Layout> {
    if samples == 3 {
        return Some(Layout::Linear);
    }
    let repeat = ifd.numbers(CFA_REPEAT).unwrap_or_else(|| vec![2, 2]);
    let &[a, b, c, d] = ifd.bytes(CFA_PATTERN)? else { return None };
    if repeat != [2, 2] || [a, b, c, d].iter().any(|&colour| colour > 2) {
        return None;
    }
    Some(Layout::Bayer([[a, b], [c, d]]))
}

/// What a sample of no light and of full light read, per place in the
/// black level's repeating pattern, and the table that straightens them.
#[derive(Clone, Debug)]
struct Levels {
    table: Vec<u16>,
    black: Vec<f32>,
    repeat: (usize, usize),
    white: f32,
}

impl Levels {
    fn of(ifd: &Ifd<'_>, samples: usize) -> Option<Self> {
        let table = ifd.numbers(LINEARIZATION).unwrap_or_default();
        let table = table.into_iter().map(|v| u16::try_from(v).unwrap_or(u16::MAX)).collect();
        let repeat = ifd.numbers(BLACK_REPEAT).unwrap_or_else(|| vec![1, 1]);
        let [rows, columns] = repeat[..] else { return None };
        let repeat = (usize::try_from(rows).ok()?.max(1), usize::try_from(columns).ok()?.max(1));
        let black: Vec<f32> = ifd
            .reals(BLACK_LEVEL)
            .unwrap_or_else(|| vec![0.0])
            .into_iter()
            .map(f32::nearest_from)
            .collect();
        let white = ifd.number_at(WHITE_LEVEL, 0).map_or(65535.0, f32::nearest_from);
        let wanted = repeat.0 * repeat.1 * samples;
        let black = if black.len() == wanted {
            black
        } else {
            vec![black.first().copied().unwrap_or(0.0); wanted]
        };
        Some(Self { table, black, repeat, white })
    }

    /// Every sample as light: straightened, less its black, over the range.
    fn light(&self, samples: &[u16], shape: &Shape) -> Vec<f32> {
        samples
            .iter()
            .enumerate()
            .map(|(index, &raw)| {
                let value = self
                    .table
                    .get(usize::from(raw))
                    .or_else(|| self.table.last())
                    .copied()
                    .unwrap_or(raw);
                let (pixel, sample) = (index / shape.samples, index % shape.samples);
                let (x, y) = (pixel % shape.width, pixel / shape.width);
                let cell = ((y % self.repeat.0) * self.repeat.1 + x % self.repeat.1)
                    * shape.samples
                    + sample;
                let black = self.black.get(cell).copied().unwrap_or_default();
                ((f32::from(value) - black) / (self.white - black).max(1.0)).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// The active area of the sensor: the pixels that saw light.
fn active(ifd: &Ifd<'_>, samples: Vec<u16>, shape: Shape) -> (Vec<u16>, Shape) {
    let area = ifd.numbers(ACTIVE_AREA).and_then(|area| <[_; 4]>::try_from(area).ok());
    let Some([top, left, bottom, right]) = area else { return (samples, shape) };
    let edge = |value, most: usize| usize::try_from(value).unwrap_or(most).min(most);
    let (top, left) = (edge(top, shape.height), edge(left, shape.width));
    let (bottom, right) = (edge(bottom, shape.height), edge(right, shape.width));
    if bottom <= top
        || right <= left
        || (top, left, bottom, right) == (0, 0, shape.height, shape.width)
    {
        return (samples, shape);
    }
    let rows = (top..bottom).flat_map(|y| {
        let start = y * shape.row() + left * shape.samples;
        samples.iter().skip(start).take((right - left) * shape.samples).copied()
    });
    (rows.collect(), Shape { width: right - left, height: bottom - top, ..shape })
}

#[cfg(test)]
mod tests;
