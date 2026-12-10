//! A DNG's sensor data: the directory that holds it, its samples unpacked
//! or decompressed, and each turned into light from nought to one.

use rayon::prelude::*;

use super::ljpeg;
use super::tiff::{Ifd, Order};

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
            std::array::from_fn(|x| self.pattern[(y + top) % 2][(x + left) % 2])
        });
        let samples = (top..top + height)
            .flat_map(|y| self.samples[y * self.width + left..][..width].iter().copied())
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
                    let black = black[usize::from(pattern[y % 2][x % 2])];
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
    #[expect(clippy::cast_precision_loss, reason = "readings fit in f32")]
    pub(super) fn white(&self, bits: u32) -> f32 {
        let full = (1_u32 << bits.min(16)) - 1;
        let counts = self.counts();
        let piles = counts.iter().filter_map(|counts| {
            let pixels: u64 = counts.iter().map(|&count| u64::from(count)).sum();
            let top = counts.iter().rposition(|&count| count >= 4)?;
            let window = |end: usize| -> u64 {
                counts[end.saturating_sub(16)..=end].iter().map(|&count| u64::from(count)).sum()
            };
            let (pile, below) = (window(top), window(top.saturating_sub(17)));
            (pile >= 16 && pile * 10_000 >= pixels && pile >= below * 4).then_some(top)
        });
        piles.min().map_or(full as f32, |top| top as f32)
    }

    /// How many readings of each colour there are at each value.
    fn counts(&self) -> [Vec<u32>; 3] {
        let empty = || std::array::from_fn(|_| vec![0_u32; 1 << 16]);
        self.samples
            .par_chunks(self.width * 64)
            .enumerate()
            .fold(empty, |mut counts: [Vec<u32>; 3], (block, rows)| {
                for (index, &value) in rows.iter().enumerate() {
                    let (x, y) = (index % self.width, block * 64 + index / self.width);
                    let colour = usize::from(self.pattern[y % 2][x % 2]);
                    counts[colour][usize::from(value)] += 1;
                }
                counts
            })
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

/// The sensor data of the directory, read from the file.
pub(super) fn read(file: &[u8], order: Order, ifd: &Ifd<'_>) -> Option<Sensor> {
    let shape = Shape::of(ifd)?;
    let layout = layout(ifd, shape.samples)?;
    let levels = Levels::of(ifd, shape.samples)?;
    let pieces = pieces(file, ifd, &shape)?;
    let stored_bits = pieces.iter().map(|piece| piece.bytes.len()).sum::<usize>().saturating_mul(8);
    let count = shape.row() * shape.height;
    // Stored as they are, every bit must be there; packed, each sample takes
    // a bit at least. A file claiming more than its data could hold is
    // refused before room is made for it.
    let samples = match ifd.number_at(COMPRESSION, 0)? {
        1 if stored_bits >= count * shape.bits as usize => uncompressed(order, &pieces, &shape),
        7 if stored_bits >= count => lossless(&pieces, &shape)?,
        _ => return None,
    };
    // The filter pattern, black levels and crop count from the active area.
    let (samples, shape) = active(ifd, samples, shape);
    let light = levels.light(&samples, &shape);
    Some(Sensor { width: shape.width, height: shape.height, layout, light })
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
        let width = usize::try_from(ifd.number_at(WIDTH, 0)?).ok()?;
        let height = usize::try_from(ifd.number_at(HEIGHT, 0)?).ok()?;
        let samples = usize::try_from(ifd.number_at(SAMPLES, 0).unwrap_or(1)).ok()?;
        let bits = u32::try_from(ifd.number_at(BITS, 0).unwrap_or(16)).ok()?;
        let fits = width > 0 && height > 0 && width.checked_mul(height)? <= MOST_PIXELS;
        (fits && matches!(samples, 1 | 3) && (8..=16).contains(&bits)).then_some(Self {
            width,
            height,
            samples,
            bits,
        })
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
        let row_bytes = (piece.wide * shape.samples * shape.bits as usize).div_ceil(8);
        let count = piece.wide.min(shape.width.saturating_sub(piece.left)) * shape.samples;
        for y in 0..piece.long.min(shape.height.saturating_sub(piece.top)) {
            let Some(row) = piece.bytes.get(y * row_bytes..(y + 1) * row_bytes) else { break };
            let target = (piece.top + y) * shape.row() + piece.left * shape.samples;
            for (index, slot) in out[target..target + count].iter_mut().enumerate() {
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
            let start = index * bits as usize;
            (0..bits as usize).fold(0, |value, bit| {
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
            out[target..target + count].copy_from_slice(&row[..count]);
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
    let pattern = ifd.bytes(CFA_PATTERN)?;
    if repeat != [2, 2] || pattern.len() != 4 || pattern.iter().any(|&colour| colour > 2) {
        return None;
    }
    Some(Layout::Bayer([[pattern[0], pattern[1]], [pattern[2], pattern[3]]]))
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
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "levels fit in 16 bits"
    )]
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
            .map(|v| v as f32)
            .collect();
        let white = ifd.number_at(WHITE_LEVEL, 0).map_or(65535.0, |v| v as f32);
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
                let black = self.black[cell];
                ((f32::from(value) - black) / (self.white - black).max(1.0)).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// The active area of the sensor: the pixels that saw light.
fn active(ifd: &Ifd<'_>, samples: Vec<u16>, shape: Shape) -> (Vec<u16>, Shape) {
    let Some(area) = ifd.numbers(ACTIVE_AREA).filter(|area| area.len() == 4) else {
        return (samples, shape);
    };
    let edge = |at: usize, most: usize| usize::try_from(area[at]).unwrap_or(most).min(most);
    let (top, left) = (edge(0, shape.height), edge(1, shape.width));
    let (bottom, right) = (edge(2, shape.height), edge(3, shape.width));
    if bottom <= top
        || right <= left
        || (top, left, bottom, right) == (0, 0, shape.height, shape.width)
    {
        return (samples, shape);
    }
    let rows = (top..bottom).flat_map(|y| {
        let start = y * shape.row() + left * shape.samples;
        samples[start..start + (right - left) * shape.samples].iter().copied()
    });
    (rows.collect(), Shape { width: right - left, height: bottom - top, ..shape })
}

#[cfg(test)]
mod tests;
