//! Lossless JPEG (ITU T.81, process 14), which DNG uses to pack sensor
//! data without losing any of it: each sample is predicted from the ones
//! before it and only the Huffman-coded difference is kept.

use rayon::prelude::*;
use sin_cast::SaturatingFrom;

use super::bits::Reader;

pub(crate) mod codes;
pub(super) use codes::Table;

/// No frame may hold more samples than this, a 400-megapixel tile.
const MOST_SAMPLES: usize = 400_000_000;

/// What the frame and scan headers say.
#[derive(Clone, Debug, Default)]
struct Frame {
    precision: u8,
    width: usize,
    height: usize,
    components: usize,
    tables: Vec<usize>,
    predictor: u8,
    restart: usize,
}

/// A decoded frame: its size, the bits of each sample, and every sample,
/// row by row, the components of each pixel side by side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    pub width: usize,
    pub height: usize,
    pub components: usize,
    pub precision: u8,
    pub samples: Vec<u16>,
}

impl Decoded {
    const fn of(frame: &Frame, samples: Vec<u16>) -> Self {
        let (width, height, components) = (frame.width, frame.height, frame.components);
        Self { width, height, components, precision: frame.precision, samples }
    }
}

/// Decodes a lossless JPEG; none when it is not one or is broken.
pub(super) fn decode(bytes: &[u8]) -> Option<Decoded> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut headers = Headers::default();
    let mut at = 2;
    loop {
        let (marker, body, next) = segment(bytes, at)?;
        if marker == 0xDA {
            start_scan(body, &mut headers.frame)?;
            return headers.scan(bytes.get(next..)?);
        }
        headers.read(marker, body)?;
        at = next;
    }
}

/// What the segments before the scan say.
#[derive(Default)]
struct Headers {
    tables: [Option<Table>; 4],
    frame: Frame,
}

impl Headers {
    /// One segment; none for a kind of JPEG not read here.
    fn read(&mut self, marker: u8, body: &[u8]) -> Option<()> {
        match marker {
            0xC4 => huffman(body, &mut self.tables),
            0xC3 => start_frame(body, &mut self.frame),
            0xDD => {
                self.frame.restart =
                    usize::from(u16::from_be_bytes(body.get(..2)?.try_into().ok()?));
                Some(())
            }
            0xC0..=0xC2 | 0xC5..=0xCF => None,
            _ => Some(()),
        }
    }

    /// The scan's samples. Every sample takes a bit at least, so a frame
    /// bigger than its data could hold is refused before room is made.
    fn scan(&self, data: &[u8]) -> Option<Decoded> {
        let frame = &self.frame;
        let size = frame.width * frame.height * frame.components;
        let tables = frame.tables.iter().map(|&t| self.tables.get(t)?.as_ref());
        let chosen: Vec<&Table> = tables.collect::<Option<_>>()?;
        (size <= data.len().saturating_mul(8)).then(|| samples(frame, &chosen, data)).flatten()
    }
}

/// The marker at `at`, its body and where the next segment starts.
fn segment(bytes: &[u8], at: usize) -> Option<(u8, &[u8], usize)> {
    let mut at = at;
    while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
        at += 1;
    }
    if *bytes.get(at)? != 0xFF {
        return None;
    }
    let marker = *bytes.get(at + 1)?;
    let length = usize::from(u16::from_be_bytes(bytes.get(at + 2..at + 4)?.try_into().ok()?));
    let body = bytes.get(at + 4..(at + 2).checked_add(length)?)?;
    Some((marker, body, at + 2 + length))
}

fn huffman(mut body: &[u8], tables: &mut [Option<Table>; 4]) -> Option<()> {
    while let Some((&which, rest)) = body.split_first() {
        let counts = rest.get(..16)?;
        let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
        let symbols = rest.get(16..16 + total)?;
        *tables.get_mut(usize::from(which & 3))? = Some(Table::new(counts, symbols)?);
        body = rest.get(16 + total..)?;
    }
    Some(())
}

fn start_frame(body: &[u8], frame: &mut Frame) -> Option<()> {
    let [precision, h1, h0, w1, w0, components] = *body.get(..6)? else { return None };
    frame.precision = precision;
    frame.height = usize::from(u16::from_be_bytes([h1, h0]));
    frame.width = usize::from(u16::from_be_bytes([w1, w0]));
    frame.components = usize::from(components);
    let fits = (2..=16).contains(&precision) && (1..=4).contains(&components);
    let size = frame.width.checked_mul(frame.height)?.checked_mul(frame.components)?;
    (fits && size <= MOST_SAMPLES).then_some(())
}

fn start_scan(body: &[u8], frame: &mut Frame) -> Option<()> {
    let count = usize::from(*body.first()?);
    if count == 0 || count != frame.components {
        return None;
    }
    frame.tables = (0..count)
        .map(|index| body.get(2 + index * 2).map(|t| usize::from(t >> 4)))
        .collect::<Option<_>>()?;
    let after = 1 + count * 2;
    frame.predictor = *body.get(after)?;
    // WHY: a point transform, which loses the low bits, is not lossless
    let transform = *body.get(after + 2)? & 15;
    ((1..=7).contains(&frame.predictor) && transform == 0).then_some(())
}

/// Every sample of the scan. The rows from one restart marker to the next
/// need nothing of the others, and are decoded side by side.
fn samples(frame: &Frame, chosen: &[&Table], data: &[u8]) -> Option<Decoded> {
    let row = frame.width * frame.components;
    let part = rows_per_restart(frame)?.saturating_mul(row).max(1);
    let mut out = vec![0_u16; row * frame.height];
    let mut scans = codes::pieces(data);
    scans.resize_with(scans.len().max(out.len().div_ceil(part)), Vec::new);
    let lines = Lines { row, predictor: frame.predictor, middle: 1 << (frame.precision - 1) };
    let parts = out.par_chunks_mut(part).zip(&scans);
    parts.map(|(part, scan)| lines.decoded(part, chosen, scan)).collect::<Option<()>>()?;
    Some(Decoded::of(frame, out))
}

/// Rows between restart markers. A restart interval is only met here in
/// whole rows; others are refused.
const fn rows_per_restart(frame: &Frame) -> Option<usize> {
    let width = if frame.width == 0 { 1 } else { frame.width };
    match frame.restart {
        0 => Some(usize::MAX),
        pixels if pixels % width == 0 => Some(pixels / width),
        _ => None,
    }
}

/// How rows of samples are predicted.
#[derive(Clone, Copy)]
struct Lines {
    /// How many samples a row has.
    row: usize,
    predictor: u8,
    /// What the first sample of all is predicted as.
    middle: u16,
}

impl Lines {
    /// The rows of one scan, the first predicted from the left alone.
    fn decoded(self, part: &mut [u16], chosen: &[&Table], scan: &[u8]) -> Option<()> {
        let (mut bits, start) = (Reader::new(scan), vec![self.middle; self.row]);
        let (mut above, mut lines) = (&start[..], Self { predictor: 1, ..self });
        for row in part.chunks_mut(self.row) {
            lines.line(row, above, (chosen, &mut bits))?;
            above = row;
            lines = self;
        }
        Some(())
    }

    /// One row, each sample its prediction from those left of, above and
    /// above left of it, plus the coded difference (T.81 H.1.2.1). The
    /// first of each component is predicted from the one above.
    fn line(
        self,
        row: &mut [u16],
        above: &[u16],
        (chosen, bits): (&[&Table], &mut Reader<'_>),
    ) -> Option<()> {
        let mut near = [[0; 2]; 4];
        near.iter_mut().zip(above).for_each(|(near, up)| *near = [i32::from(*up); 2]);
        let pixels = row.chunks_exact_mut(chosen.len()).zip(above.chunks_exact(chosen.len()));
        for (pixel, above) in pixels {
            let samples = pixel.iter_mut().zip(above).zip(chosen);
            for (((sample, up), table), [left, corner]) in samples.zip(&mut near) {
                let up = i32::from(*up);
                let value = self.blend(*left, up, *corner) + difference(table, bits)?;
                *left = value & 0xFFFF;
                *corner = up;
                *sample = u16::saturating_from(*left);
            }
        }
        Some(())
    }

    /// The predictor's blend of the samples left of, above and above left
    /// of one (T.81 Table H.1).
    #[inline]
    const fn blend(self, left: i32, up: i32, corner: i32) -> i32 {
        match self.predictor {
            1 => left,
            2 => up,
            3 => corner,
            4 => left + up - corner,
            5 => left + ((up - corner) >> 1),
            6 => up + ((left - corner) >> 1),
            _ => (left + up) >> 1,
        }
    }
}

/// One coded difference: a Huffman-coded size, then that many bits.
#[inline]
fn difference(table: &Table, bits: &mut Reader<'_>) -> Option<i32> {
    let ahead = bits.ahead();
    let (length, size) = table.first(ahead)?;
    let size = u32::from(size);
    if size >= 16 {
        bits.pass(length);
        return (size == 16).then_some(32768);
    }
    bits.pass(length + size);
    Some(extended(ahead << length, size))
}

/// The number kept in the first `size` bits of `bits`, up to 15: the lower
/// half stands for the numbers below nought.
#[inline]
#[must_use]
pub fn extended(bits: u32, size: u32) -> i32 {
    let value = i32::saturating_from(bits.unbounded_shr(32 - size));
    let is_below = value < (1 << size) >> 1;
    if is_below { value - (1 << size) + 1 } else { value }
}

#[cfg(test)]
pub(super) mod tests;
