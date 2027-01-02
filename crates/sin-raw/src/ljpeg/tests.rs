use super::*;

/// How samples sit in the frame, and which predictor the scan uses.
#[derive(Clone, Copy)]
struct Place {
    width: usize,
    components: usize,
    predictor: u8,
}

impl Place {
    /// The prediction for one sample from those left of, above and above
    /// left of it: the first of a line after a restart is the middle
    /// value, the rest of that line their left neighbour, and the first of
    /// other lines the sample above.
    fn predict(
        self,
        out: &[u16],
        (x, y, c): (usize, usize, usize),
        first_line: bool,
        initial: i32,
    ) -> i32 {
        let at = |x: usize, y: usize| i32::from(out[(y * self.width + x) * self.components + c]);
        let lines = Lines { row: self.width, predictor: self.predictor, middle: 0 };
        match (first_line, x) {
            (true, 0) => initial,
            (true, _) => at(x - 1, y),
            (false, 0) => at(0, y - 1),
            (false, _) => lines.blend(at(x - 1, y), at(x, y - 1), at(x - 1, y - 1)),
        }
    }
}

/// How a test stream is coded.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Coding {
    pub precision: u8,
    pub predictor: u8,
    /// Pixels between restart markers, or nought for none.
    pub restart: usize,
}

pub(crate) const PLAIN: Coding = Coding { precision: 16, predictor: 1, restart: 0 };

/// Code lengths for the 17 difference sizes: six of three bits, then two
/// each of four to eight bits, then one of nine.
const COUNTS: [u8; 16] = [0, 0, 6, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0];

/// Each size's code and its length, as T.81 annex C makes them.
fn codes() -> Vec<(u16, u8)> {
    let mut codes = Vec::new();
    let mut code = 0_u16;
    for (length, &count) in (1_u8..).zip(&COUNTS) {
        for _ in 0..count {
            codes.push((code, length));
            code += 1;
        }
        code <<= 1;
    }
    codes
}

/// Bits written most significant first, with a zero stuffed after 0xFF.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    byte: u8,
    used: u8,
}

impl Writer {
    fn put(&mut self, value: u32, count: u8) {
        for bit in (0..count).rev() {
            self.byte = (self.byte << 1) | u8::from(value >> bit & 1 == 1);
            self.used += 1;
            if self.used == 8 {
                self.flush_byte();
            }
        }
    }

    fn flush_byte(&mut self) {
        self.bytes.push(self.byte);
        if self.byte == 0xFF {
            self.bytes.push(0);
        }
        (self.byte, self.used) = (0, 0);
    }

    /// Pads the last byte with ones.
    fn pad(&mut self) {
        while self.used != 0 {
            self.put(1, 1);
        }
    }
}

fn marker(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend([0xFF, marker]);
    out.extend(u16::try_from(body.len() + 2).expect("short").to_be_bytes());
    out.extend(body);
}

/// A lossless JPEG of `samples`, row by row, components side by side.
pub(crate) fn encode(width: usize, components: usize, samples: &[u16], coding: Coding) -> Vec<u8> {
    let height = samples.len() / (width * components);
    let mut out = headers((width, height, components), coding);
    out.extend(coded(width, components, samples, coding));
    out.extend([0xFF, 0xD9]);
    out
}

/// Everything before the coded data: the table, the frame and the scan.
fn headers((width, height, components): (usize, usize, usize), coding: Coding) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    let table: Vec<u8> = std::iter::once(0).chain(COUNTS).chain(0..=16).collect();
    marker(&mut out, 0xC4, &table);
    let size = |v: usize| u16::try_from(v).expect("small").to_be_bytes();
    let ids = (1..=components).map(|c| u8::try_from(c).expect("few"));
    let mut frame = [&[coding.precision][..], &size(height), &size(width)].concat();
    frame.push(u8::try_from(components).expect("few"));
    frame.extend(ids.clone().flat_map(|id| [id, 0x11, 0]));
    marker(&mut out, 0xC3, &frame);
    if coding.restart > 0 {
        marker(&mut out, 0xDD, &size(coding.restart));
    }
    let mut scan = vec![u8::try_from(components).expect("few")];
    scan.extend(ids.flat_map(|id| [id, 0]));
    scan.extend([coding.predictor, 0, 0]);
    marker(&mut out, 0xDA, &scan);
    out
}

/// The scan's coded data.
fn coded(width: usize, components: usize, samples: &[u16], coding: Coding) -> Vec<u8> {
    let codes = codes();
    let place = Place { width, components, predictor: coding.predictor };
    let rows = if coding.restart == 0 { usize::MAX } else { coding.restart / width };
    let initial = 1_i32 << (coding.precision - 1);
    let mut writer = Writer::default();
    for y in 0..samples.len() / (width * components) {
        let first_line = y % rows == 0;
        if first_line && y > 0 {
            writer.pad();
            writer.bytes.extend([0xFF, 0xD0 + u8::try_from((y / rows - 1) % 8).expect("small")]);
        }
        for (x, c) in (0..width).flat_map(|x| (0..components).map(move |c| (x, c))) {
            let predicted = place.predict(samples, (x, y, c), first_line, initial);
            let sample = i32::from(samples[(y * width + x) * components + c]);
            put_difference(&mut writer, &codes, sample - predicted);
        }
    }
    writer.pad();
    writer.bytes
}

fn put_difference(writer: &mut Writer, codes: &[(u16, u8)], difference: i32) {
    let mut difference = difference.rem_euclid(65536);
    if difference > 32768 {
        difference -= 65536;
    }
    let size =
        if difference == 32768 { 16 } else { 32 - difference.unsigned_abs().leading_zeros() };
    let (code, length) = codes[usize::try_from(size).expect("small")];
    writer.put(u32::from(code), length);
    if (1..16).contains(&size) {
        let (bits, count) = extra_bits(difference, size);
        writer.put(bits, count);
    }
}

/// The bits JPEG keeps after a difference's length: the difference in
/// `size` bits, one less when it is below nought.
pub(crate) fn extra_bits(difference: i32, size: u32) -> (u32, u8) {
    let extra = if difference < 0 { difference - 1 } else { difference };
    (extra.cast_unsigned() & ((1 << size) - 1), u8::try_from(size).expect("small"))
}

/// Samples that wander, jump and wrap, like a sensor's and worse.
fn wandering(count: usize, precision: u8) -> Vec<u16> {
    let most = (1_u32 << precision) - 1;
    let mut state = 12_345_u32;
    (0..count)
        .map(|index| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let value = if index % 7 == 0 { state >> 8 } else { (state >> 20) + 1000 };
            u16::try_from(value & most).expect("masked")
        })
        .collect()
}

#[test]
fn every_predictor_gives_back_what_was_packed() {
    for predictor in 1..=7 {
        let original = wandering(9 * 5, 16);
        let coding = Coding { predictor, ..PLAIN };
        let decoded = decode(&encode(9, 1, &original, coding)).expect("decodes");
        assert_eq!((decoded.width, decoded.height, decoded.components), (9, 5, 1));
        assert_eq!(decoded.samples, original, "predictor {predictor}");
    }
}

#[test]
fn components_precision_and_restarts_are_followed() {
    let original = wandering(6 * 2 * 8, 12);
    for coding in [
        Coding { precision: 12, predictor: 6, restart: 12 },
        Coding { precision: 12, predictor: 4, restart: 6 },
    ] {
        let decoded = decode(&encode(6, 2, &original, coding)).expect("decodes");
        assert_eq!(decoded.components, 2);
        assert_eq!(decoded.samples, original, "{coding:?}");
    }
}

#[test]
fn the_biggest_jump_has_a_code_of_its_own() {
    let original = vec![0, 32768, 65535, 0];
    let decoded = decode(&encode(4, 1, &original, PLAIN)).expect("decodes");
    assert_eq!(decoded.samples, original);
}

/// A good stream with one byte changed, counted from a marker's body.
fn changed(good: &[u8], marker: u8, at: usize, value: u8) -> Vec<u8> {
    let place = good.windows(2).position(|pair| pair == [0xFF, marker]).expect("the marker");
    let mut changed = good.to_vec();
    changed[place + 4 + at] = value;
    changed
}

#[test]
fn a_file_cut_short_still_gives_a_picture() {
    let good =
        encode(6, 1, &wandering(6 * 8, 12), Coding { precision: 12, predictor: 1, restart: 6 });
    let decoded = decode(&good[..good.len() - 12]).expect("decodes");
    assert_eq!(decoded.samples.len(), 6 * 8);
}

#[test]
fn a_scan_before_any_frame_is_refused() {
    let mut bytes = vec![0xFF, 0xD8];
    marker(&mut bytes, 0xDA, &[0, 1, 0, 0]);
    assert_eq!(decode(&bytes), None);
}

#[test]
fn what_is_not_lossless_jpeg_is_refused() {
    let good = encode(4, 1, &wandering(8, 16), PLAIN);
    let frame = good.windows(2).position(|pair| pair == [0xFF, 0xC3]).expect("frame");
    let mut baseline = good.clone();
    baseline[frame + 1] = 0xC0;
    let broken = [
        b"not a jpeg".to_vec(),
        baseline,
        changed(&good, 0xC3, 0, 1),
        changed(&good, 0xC3, 5, 5),
        good[..frame].to_vec(),
    ];
    for bytes in broken {
        assert_eq!(decode(&bytes), None);
    }
}

#[test]
fn scans_not_read_here_are_refused() {
    let good = encode(4, 1, &wandering(8, 16), PLAIN);
    let broken = [
        changed(&good, 0xDA, 0, 2),
        changed(&good, 0xDA, 2, 0x10),
        changed(&good, 0xDA, 3, 0),
        changed(&good, 0xDA, 5, 1),
    ];
    for bytes in broken {
        assert_eq!(decode(&bytes), None);
    }
}

#[test]
fn broken_tables_sizes_and_restarts_are_refused() {
    let mut huge = vec![0xFF, 0xD8];
    marker(&mut huge, 0xC3, &[16, 0xFF, 0xFF, 0xFF, 0xFF, 4]);
    let mut short_table = vec![0xFF, 0xD8];
    marker(&mut short_table, 0xC4, &[0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    let mut odd_restart = encode(4, 1, &wandering(8, 16), PLAIN);
    let scan = odd_restart.windows(2).position(|pair| pair == [0xFF, 0xDA]).expect("scan");
    odd_restart.splice(scan..scan, [0xFF, 0xDD, 0, 4, 0, 3]);
    for bytes in [huge, short_table, odd_restart] {
        assert_eq!(decode(&bytes), None);
    }
}

#[test]
fn a_size_past_sixteen_is_refused() {
    let mut bytes = vec![0xFF, 0xD8];
    let mut table = vec![0, 1];
    table.extend([0; 15]);
    table.push(17);
    marker(&mut bytes, 0xC4, &table);
    marker(&mut bytes, 0xC3, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
    marker(&mut bytes, 0xDA, &[1, 1, 0, 1, 0, 0]);
    bytes.extend([0x00, 0xFF, 0xD9]);
    assert_eq!(decode(&bytes), None);
}

#[test]
fn padding_between_markers_and_other_segments_are_passed_over() {
    let original = wandering(5 * 3, 16);
    let mut bytes = encode(5, 1, &original, PLAIN);
    let mut extra = Vec::new();
    marker(&mut extra, 0xE1, b"anything");
    extra.insert(0, 0xFF);
    bytes.splice(2..2, extra);
    assert_eq!(decode(&bytes).expect("decodes").samples, original);
}
