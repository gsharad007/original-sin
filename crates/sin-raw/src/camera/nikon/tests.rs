use super::*;
use crate::fixture::{CameraFile, Value};
use crate::scene::{LONG, WIDE, developed, miss, readings};

const RGGB: [[u8; 2]; 2] = [[0, 1], [1, 2]];

/// Each value's code and its length in one of Nikon's tables, made as
/// Huffman codes are, shortest first.
fn codes(table: usize) -> Vec<(u8, u16, u8)> {
    let (counts, symbols) = TABLES[table];
    let (mut code, mut out, mut next) = (0_u16, Vec::new(), symbols.iter());
    for (length, &count) in (1_u8..).zip(&counts) {
        for _ in 0..count {
            out.push((*next.next().expect("a symbol"), code, length));
            code += 1;
        }
        code <<= 1;
    }
    out
}

/// Bits written most significant first, with nothing stuffed.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    used: u8,
}

impl Writer {
    fn put(&mut self, value: u32, count: u8) {
        for bit in (0..count).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let last = self.bytes.last_mut().expect("a byte");
            *last |= u8::from(value >> bit & 1 == 1) << (7 - self.used % 8);
            self.used = (self.used + 1) % 8;
        }
    }
}

/// Readings packed as Nikon's lossless 12-bit scheme packs them, each
/// predicted as the decoder predicts it from first predictions of 2048.
fn packed(samples: &[u16], width: usize) -> Vec<u8> {
    let codes = codes(2);
    let mut writer = Writer::default();
    let mut first = [[2048_i32; 2]; 2];
    for (row, line) in samples.chunks(width).enumerate() {
        let mut last = [0_i32; 2];
        for (column, &value) in line.iter().enumerate() {
            let value = i32::from(value);
            let predicted = if column < 2 { first[row & 1][column] } else { last[column & 1] };
            put(&mut writer, &codes, value - predicted);
            if column < 2 {
                first[row & 1][column] = value;
            }
            last[column & 1] = value;
        }
    }
    writer.bytes
}

/// One difference: the code for its length, then its bits, one less when
/// it is below nought, as in JPEG.
fn put(writer: &mut Writer, codes: &[(u8, u16, u8)], difference: i32) {
    let size = 32 - difference.unsigned_abs().leading_zeros();
    let &(_, code, length) =
        codes.iter().find(|(symbol, _, _)| u32::from(*symbol) == size).expect("a code");
    writer.put(u32::from(code), length);
    let extra = if difference < 0 { difference - 1 } else { difference };
    writer.put(extra.cast_unsigned() & ((1 << size) - 1), u8::try_from(size).expect("small"));
}

/// The maker note's linearisation tag for lossless 12 bits, first
/// predictions of 2048 and no curve.
fn lossless_meta() -> Vec<u8> {
    let mut meta = vec![0x46, 0x30];
    meta.extend([2048_u16; 4].iter().flat_map(|v| v.to_be_bytes()));
    meta.extend([0, 0]);
    meta
}

/// The sensor's directory: 12 bits, compressed, red at the top left.
fn raw_tags(width: u32, height: u32) -> Vec<(u16, Value)> {
    vec![
        (254, Value::Longs(vec![0])),
        (256, Value::Longs(vec![width])),
        (257, Value::Longs(vec![height])),
        (258, Value::Shorts(vec![12])),
        (259, Value::Shorts(vec![34713])),
        (262, Value::Shorts(vec![32803])),
        (33421, Value::Shorts(vec![2, 2])),
        (33422, Value::Bytes(vec![0, 1, 1, 2])),
    ]
}

/// A NEF of the made-up scene, 12 bits from a black of 150, packed by
/// Nikon's lossless scheme.
fn nef() -> CameraFile {
    let samples = readings(RGGB, (150.0, 4095.0), 0);
    let long = |v: usize| u32::try_from(v).expect("small");
    CameraFile {
        big: true,
        main: vec![(271, Value::Text("NIKON CORPORATION".into()))],
        raw: raw_tags(long(WIDE), long(LONG)),
        data: packed(&samples, WIDE),
        note: vec![
            (LINEARIZATION, Value::Undefined(lossless_meta())),
            (BLACK, Value::Shorts(vec![600; 4])),
        ],
        ..CameraFile::default()
    }
}

fn camera(file: &CameraFile) -> Option<Camera> {
    let bytes = file.bytes();
    read(&bytes, &tiff::directories(&bytes)?)
}

#[test]
fn a_lossless_nef_gives_back_every_reading_and_matches_its_jpeg() {
    let camera = camera(&nef()).expect("read");
    assert_eq!(camera.readings.samples, readings(RGGB, (150.0, 4095.0), 0));
    assert_eq!(camera.black, ([150.0; 3], true), "the note's black is at fourteen bits");
    assert_eq!(camera.bits, 12);
    let picture = developed(&nef().bytes()).expect("develops");
    assert_eq!((picture.width(), picture.height()), (128, 96));
    assert!(miss(&picture) <= 6, "missed the JPEG by {}", miss(&picture));
}

#[test]
fn a_nef_stored_as_it_is_reads_two_bytes_a_reading() {
    let samples = readings(RGGB, (0.0, 4095.0), 0);
    let mut file = nef();
    file.data = samples.iter().flat_map(|v| v.to_be_bytes()).collect();
    file.raw.push((259, Value::Shorts(vec![1])));
    file.raw.retain(|(tag, value)| *tag != 259 || matches!(value, Value::Shorts(v) if v == &[1]));
    file.note.retain(|(tag, _)| *tag != BLACK);
    let camera = camera(&file).expect("read");
    assert_eq!(camera.readings.samples, samples);
    assert_eq!(camera.black, ([0.0; 3], false), "no black in the note, so a guess");
}

#[test]
fn compressed_data_without_its_note_or_bits_is_refused() {
    let mut file = nef();
    file.note.clear();
    assert!(camera(&file).is_none(), "the note says how it was packed");
    let mut file = nef();
    file.data.truncate(10);
    assert!(camera(&file).is_none(), "too little data for its readings");
    let mut file = nef();
    file.raw.retain(|(tag, _)| *tag != 259);
    file.raw.push((259, Value::Shorts(vec![7])));
    assert!(camera(&file).is_none(), "a compression not read here");
}

#[test]
fn lossy_rows_change_table_at_the_split_and_pass_through_the_curve() {
    let mut curve: Vec<u16> = (0..=u16::MAX).take(CURVE).collect();
    curve[100] = 777;
    let scheme = Scheme { table: 0, split: 1, first: [[100; 2]; 2], curve };
    let mut writer = Writer::default();
    // Nothing changes along the rows, coded in the first table then the
    // second, which give nought codes of different lengths.
    for table in [0, 0, 0, 0, 1, 1, 1, 1] {
        put(&mut writer, &codes(table), 0);
    }
    assert_eq!(scheme.decode(&writer.bytes, (4, 2)), Some(vec![777; 8]));
    let mut meta = vec![0x44, 0x10];
    meta.extend([100_u16, 100, 100, 100, 3, 10, 20, 30].iter().flat_map(|v| v.to_be_bytes()));
    let listed = Scheme::of(&meta, Order::Big, 12).expect("a scheme");
    assert_eq!((&listed.curve[..4], listed.split), (&[10, 20, 30, 3][..], 0), "point by point");
}

#[test]
fn differences_shifted_by_lossy_tables_put_back_a_half_step() {
    let difference_of = |symbol: u8, bytes: &[u8]| difference(symbol, &mut Bits::plain(bytes));
    assert_eq!(difference_of(0, &[0xFF]), 0);
    assert_eq!(difference_of(3, &[0b1010_0000]), 5);
    assert_eq!(difference_of(3, &[0b0100_0000]), -5);
    // Nine bits less a shift of three: six read, the low three a half step.
    assert_eq!(difference_of(0x39, &[0b1000_0000]), (64 + 1) << 3 >> 1);
    assert_eq!(difference_of(0x39, &[0b0000_0000]), (1 << 3 >> 1) - 512);
}

#[test]
fn a_lossy_scheme_draws_its_curve_between_points_and_splits() {
    let mut meta = vec![0x44, 0x20];
    meta.extend([2048_u16, 2048, 2048, 2048, 3].iter().flat_map(|v| v.to_be_bytes()));
    meta.extend([0_u16, 1000, 4000].iter().flat_map(|v| v.to_be_bytes()));
    meta.resize(564, 0);
    meta[562..564].copy_from_slice(&40_u16.to_be_bytes());
    let scheme = Scheme::of(&meta, Order::Big, 12).expect("a scheme");
    assert_eq!((scheme.table, scheme.split), (0, 40));
    assert_eq!(&scheme.curve[..3], &[0, 0, 0]);
    assert_eq!(scheme.curve[1024], 500);
    assert_eq!(scheme.curve[3072], 2500);
    let lossless =
        Scheme::of(&[0x46, 0x30, 0, 8, 0, 8, 0, 8, 0, 8, 0, 0], Order::Big, 14).expect("one");
    assert_eq!((lossless.table, lossless.first), (5, [[8, 8], [8, 8]]));
    assert_eq!(lossless.curve[1234], 1234);
    assert!(table_after_split(2).is_none() && table_after_split(3).is_some());
}
