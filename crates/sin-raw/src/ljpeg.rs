//! Lossless JPEG (ITU T.81, process 14), which DNG uses to pack sensor
//! data without losing any of it: each sample is predicted from the ones
//! before it and only the Huffman-coded difference is kept.

/// No frame may hold more samples than this, a 400-megapixel tile.
const MOST_SAMPLES: usize = 400_000_000;

/// One Huffman table, by code length, as in T.81 annex F.
#[derive(Clone, Debug, Default)]
pub(super) struct Table {
    /// The largest code of each length, or none.
    largest: [i32; 17],
    /// Where each length's symbols start, less its smallest code.
    offset: [i32; 17],
    symbols: Vec<u8>,
}

impl Table {
    /// The table with `counts[n]` codes of length `n + 1`, standing for
    /// `symbols` in turn.
    pub(super) fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let mut table = Self { largest: [-1; 17], offset: [0; 17], symbols: symbols.to_vec() };
        let (mut code, mut index) = (0_i32, 0_i32);
        let lengths = table.offset.iter_mut().zip(table.largest.iter_mut()).skip(1);
        for ((offset, largest), &count) in lengths.zip(counts) {
            let count = i32::from(count);
            if count > 0 {
                *offset = index - code;
                code += count;
                index += count;
                *largest = code - 1;
            }
            code <<= 1;
        }
        (usize::try_from(index).ok()? <= symbols.len()).then_some(table)
    }

    pub(super) fn decode(&self, bits: &mut Bits<'_>) -> Option<u8> {
        let mut code = 0_i32;
        for (&largest, &offset) in self.largest.iter().zip(&self.offset).skip(1) {
            code = (code << 1) | i32::from(bits.bit());
            if code <= largest {
                let at = usize::try_from(code + offset).ok()?;
                return self.symbols.get(at).copied();
            }
        }
        None
    }
}

/// The coded data a bit at a time, skipping the stuffed zero after each
/// 0xFF, and reading zeros past the end or a marker. Plain data, which
/// has no stuffing or markers, is read as it is.
pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    byte: u8,
    left: u8,
    stuffed: bool,
}

impl<'a> Bits<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0, byte: 0, left: 0, stuffed: true }
    }

    pub(super) const fn plain(data: &'a [u8]) -> Self {
        Self { data, at: 0, byte: 0, left: 0, stuffed: false }
    }

    fn bit(&mut self) -> u8 {
        if self.left == 0 {
            self.byte = self.next_byte();
            self.left = 8;
        }
        self.left -= 1;
        (self.byte >> self.left) & 1
    }

    fn next_byte(&mut self) -> u8 {
        let Some(&byte) = self.data.get(self.at) else { return 0 };
        if byte == 0xFF && self.stuffed {
            match self.data.get(self.at + 1) {
                Some(0) => self.at += 2,
                _ => return 0,
            }
        } else {
            self.at += 1;
        }
        byte
    }

    pub(super) fn bits(&mut self, count: u8) -> i32 {
        (0..count).fold(0, |value, _| (value << 1) | i32::from(self.bit()))
    }

    /// Skips to the byte after the next restart marker.
    fn restart(&mut self) {
        self.left = 0;
        while let Some(pair) = self.data.get(self.at..self.at + 2) {
            self.at += 1;
            if matches!(pair, [0xFF, 0xD0..=0xD7]) {
                self.at += 1;
                return;
            }
        }
    }
}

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
    if count != frame.components {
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

/// Every sample of the scan, each its prediction plus the coded difference.
fn samples(frame: &Frame, chosen: &[&Table], data: &[u8]) -> Option<Decoded> {
    let (width, components) = (frame.width, frame.components);
    let rows_per_restart = rows_per_restart(frame)?;
    let mut out = vec![0_u16; width * components * frame.height];
    let mut bits = Bits::new(data);
    let place = Place { width, components, predictor: frame.predictor };
    let initial = 1_i32 << (frame.precision - 1);
    for y in 0..frame.height {
        let first_line = y % rows_per_restart == 0;
        if first_line && y > 0 {
            bits.restart();
        }
        for (x, (c, table)) in
            (0..width).flat_map(|x| chosen.iter().enumerate().map(move |c| (x, c)))
        {
            let predicted = place.predict(&out, (x, y, c), first_line, initial);
            let value = predicted.wrapping_add(difference(table, &mut bits)?);
            *out.get_mut((y * width + x) * components + c)? = u16::try_from(value & 0xFFFF).ok()?;
        }
    }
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

/// How samples sit in the frame, and which predictor the scan uses.
#[derive(Clone, Copy)]
struct Place {
    width: usize,
    components: usize,
    predictor: u8,
}

impl Place {
    /// The prediction for one sample from those left of, above and above
    /// left of it (T.81 H.1.2.1): the first of a line after a restart is
    /// the middle value, the rest of that line their left neighbour, and
    /// the first of other lines the sample above.
    fn predict(
        self,
        out: &[u16],
        (x, y, c): (usize, usize, usize),
        first_line: bool,
        initial: i32,
    ) -> i32 {
        let at = |x: usize, y: usize| {
            out.get((y * self.width + x) * self.components + c)
                .map_or(0, |&sample| i32::from(sample))
        };
        match (first_line, x) {
            (true, 0) => initial,
            (true, _) => at(x - 1, y),
            (false, 0) => at(0, y - 1),
            (false, _) => self.blend(at(x - 1, y), at(x, y - 1), at(x - 1, y - 1)),
        }
    }

    /// The predictor's blend of the samples left of, above and above left
    /// of one (T.81 Table H.1).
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
fn difference(table: &Table, bits: &mut Bits<'_>) -> Option<i32> {
    let size = table.decode(bits)?;
    Some(match size {
        0 => 0,
        16 => 32768,
        1..=15 => {
            let value = bits.bits(size);
            if value < 1 << (size - 1) { value - (1 << size) + 1 } else { value }
        }
        _ => return None,
    })
}

#[cfg(test)]
pub(super) mod tests;
