use super::*;
use crate::fixture::{CameraFile, Value};
use crate::ljpeg::tests::{Coding, encode};
use crate::scene::{LONG, WIDE, developed, miss, readings};
use crate::tiff;

const RGGB: [[u8; 2]; 2] = [[0, 1], [1, 2]];
/// A camera's curve points, as Sony cameras give them.
const POINTS: [u16; 4] = [8000, 10400, 12900, 14100];

/// Sixteen readings of eleven bits packed as one block: the highest and
/// lowest with where they are, and the rest as seven bits above the
/// lowest, shifted as far as the spread needs.
fn block(values: &[u16; 16]) -> [u8; 16] {
    let high = (0..16).max_by_key(|&i| (values[i], std::cmp::Reverse(i))).expect("sixteen");
    let low = (0..16).filter(|&i| i != high).min_by_key(|&i| values[i]).expect("sixteen");
    let spread = u32::from(values[high] - values[low]);
    let shift = (0..4).find(|&shift| 0x80 << shift > spread).unwrap_or(4);
    let mut packed = u128::from(values[high])
        | u128::from(values[low]) << 11
        | u128::try_from(high).expect("one of sixteen") << 22
        | u128::try_from(low).expect("one of sixteen") << 26;
    let mut bit = 30;
    for (index, &value) in values.iter().enumerate() {
        if index != high && index != low {
            let step = (u32::from(value - values[low]) >> shift).min(0x7f);
            packed |= u128::from(step) << bit;
            bit += 7;
        }
    }
    packed.to_le_bytes()
}

/// For each reading of twelve bits, the compressed value the curve takes
/// nearest to it.
fn inverse(curve: &[u16]) -> Vec<u16> {
    let made: Vec<u16> = (0..2048).map(|v| curve[v << 1] >> 2).collect();
    (0..4096_u16)
        .map(|reading| {
            let at = made.partition_point(|&m| m < reading).min(2047);
            let below = at.saturating_sub(1);
            let pick = if reading - made[below].min(reading) <= made[at].saturating_sub(reading) {
                below
            } else {
                at
            };
            u16::try_from(pick).expect("eleven bits")
        })
        .collect()
}

/// The readings compressed by Sony's scheme, row by row.
fn compressed_rows(samples: &[u16], curve: &[u16]) -> Vec<u8> {
    let inverse = inverse(curve);
    let mut out = Vec::with_capacity(samples.len());
    for row in samples.chunks(WIDE) {
        for group in row.chunks(32) {
            for side in 0..2 {
                let values =
                    std::array::from_fn(|i| inverse[usize::from(group[side + i * 2]).min(4095)]);
                out.extend(block(&values));
            }
        }
    }
    out
}

fn arw(compression: u64, bits: u16, data: Vec<u8>) -> CameraFile {
    let long = |v: usize| u32::try_from(v).expect("small");
    let compression = u16::try_from(compression).expect("a TIFF short");
    CameraFile {
        main: vec![(271, Value::Text("SONY".into()))],
        raw: vec![
            (254, Value::Longs(vec![0])),
            (256, Value::Longs(vec![long(WIDE)])),
            (257, Value::Longs(vec![long(LONG)])),
            (258, Value::Shorts(vec![bits])),
            (259, Value::Shorts(vec![compression])),
            (262, Value::Shorts(vec![32803])),
            (33422, Value::Bytes(vec![0, 1, 1, 2])),
            (CURVE, Value::Shorts(POINTS.to_vec())),
        ],
        data,
        ..CameraFile::default()
    }
}

fn camera(file: &CameraFile) -> Option<Camera> {
    let bytes = file.bytes();
    read(&bytes, &tiff::directories(&bytes)?)
}

#[test]
fn a_block_gives_back_its_sixteen_readings_within_its_shift() {
    let narrow: [u16; 16] = std::array::from_fn(|i| 300 + u16::try_from(i * 7).expect("small"));
    assert_eq!(block_values(&block(&narrow)), narrow, "a spread under 128 is kept exactly");
    let wide: [u16; 16] = std::array::from_fn(|i| 100 + u16::try_from(i * 120).expect("small"));
    let back = block_values(&block(&wide));
    assert!(back.iter().zip(wide).all(|(&a, b)| b - a < 16), "{back:?}");
    assert_eq!((back[15], back[0]), (wide[15], wide[0]), "the highest and lowest exactly");
}

#[test]
fn the_curve_doubles_its_steepness_at_each_point() {
    let made = curve(Some(&POINTS.map(u64::from)));
    assert_eq!(&made[..3], &[0, 1, 2]);
    assert_eq!(made[2001] - made[2000], 2);
    assert_eq!(made[4095] - made[4094], 16);
    assert_eq!(curve(None)[10], 160, "with no points, one steep piece");
}

#[test]
fn a_compressed_arw_reads_close_to_what_was_packed_and_matches_its_jpeg() {
    let samples = readings(RGGB, (128.0, 4095.0), 0);
    let data = compressed_rows(&samples, &curve(Some(&POINTS.map(u64::from))));
    let file = arw(COMPRESSED, 8, data);
    let camera = camera(&file).expect("read");
    let close = camera.readings.samples.iter().zip(&samples).all(|(&a, &b)| a.abs_diff(b) <= 24);
    assert!(close, "compression loses little");
    assert_eq!(camera.black, ([128.0; 3], false), "no black in the file: the usual, guessed");
    assert_eq!(camera.bits, 12);
    let picture = developed(&file.bytes()).expect("develops");
    assert!(miss(&picture) <= 8, "missed the JPEG by {}", miss(&picture));
}

#[test]
fn a_black_level_the_file_does_not_give_is_found_by_the_fit() {
    let samples = readings(RGGB, (900.0, 16_383.0), 0);
    let data = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
    let file = arw(1, 14, data);
    let camera = camera(&file).expect("read");
    assert_eq!(camera.black, ([512.0; 3], false));
    let picture = developed(&file.bytes()).expect("develops");
    assert!(miss(&picture) <= 8, "missed the JPEG by {}", miss(&picture));
    let mut given = file;
    given.raw.push((BLACK[0], Value::Shorts(vec![900; 4])));
    assert_eq!(camera_black(&given), ([900.0; 3], true));
}

fn camera_black(file: &CameraFile) -> ([f32; 3], bool) {
    camera(file).expect("read").black
}

#[test]
fn other_kinds_of_arw_are_refused() {
    assert!(camera(&arw(COMPRESSED, 12, vec![0; WIDE * LONG * 2])).is_none(), "the first kind");
    assert!(camera(&arw(1, 10, vec![0; WIDE * LONG * 2])).is_none());
    assert!(camera(&arw(COMPRESSED, 8, vec![0; 100])).is_none(), "too little data");
    assert!(camera(&arw(LOSSLESS, 14, Vec::new())).is_none(), "no tiles");
}

/// Sensor pixels across and down each tile of a lossless ARW.
const TILE: (usize, usize) = (80, 64);

/// The sensor as lossless JPEG in tiles, each pixel of a tile a 2 by 2
/// block of the sensor; the tiles at the right and the bottom run past it.
fn tiles(samples: &[u16]) -> Vec<Vec<u8>> {
    let coding = Coding { precision: 14, predictor: 1, restart: 0 };
    let (wide, long) = TILE;
    let corners = (0..LONG)
        .step_by(long)
        .flat_map(|top| (0..WIDE).step_by(wide).map(move |left| (left, top)));
    corners
        .map(|(left, top)| {
            let stream: Vec<u16> = (0..wide * long)
                .map(|at| {
                    let (pixel, k) = (at / 4, at % 4);
                    let x = left + pixel % (wide / 2) * 2 + k % 2;
                    let y = top + pixel / (wide / 2) * 2 + k / 2;
                    if x < WIDE && y < LONG { samples[y * WIDE + x] } else { 0 }
                })
                .collect();
            encode(wide / 2, 4, &stream, coding)
        })
        .collect()
}

/// An ARW holding these tiles, each found where the file put it.
fn tiled_arw(tiles: &[Vec<u8>]) -> CameraFile {
    let sizes: Vec<u32> =
        tiles.iter().map(|tile| u32::try_from(tile.len()).expect("small")).collect();
    let starts = |first: u32| -> Vec<u32> {
        sizes.iter().scan(first, |at, size| Some(std::mem::replace(at, *at + size))).collect()
    };
    let mut file = arw(LOSSLESS, 14, tiles.concat());
    let tile = |v: usize| Value::Longs(vec![u32::try_from(v).expect("small")]);
    file.raw.extend([(322, tile(TILE.0)), (323, tile(TILE.1)), (325, Value::Longs(sizes.clone()))]);
    file.raw.push((324, Value::Longs(starts(0))));
    // WHY: the tiles go where the data goes, which moves only with its size
    let bytes = file.bytes();
    let found = tiff::directories(&bytes).expect("a TIFF");
    let first = sensor::raw_directory(&found).and_then(|raw| raw.number_at(273, 0));
    let first = u32::try_from(first.expect("a strip")).expect("small");
    file.raw.pop();
    file.raw.push((324, Value::Longs(starts(first))));
    file
}

#[test]
fn a_lossless_arw_is_read_from_its_tiles_and_matches_its_jpeg() {
    let samples = readings(RGGB, (512.0, 16_383.0), 0);
    let file = tiled_arw(&tiles(&samples));
    let read = camera(&file).expect("read");
    assert_eq!(read.readings.samples, samples);
    assert_eq!((read.bits, read.black), (14, ([512.0; 3], false)));
    let picture = developed(&file.bytes()).expect("develops");
    assert!(miss(&picture) <= 8, "missed the JPEG by {}", miss(&picture));
    let coding = Coding { precision: 14, predictor: 1, restart: 0 };
    let two = encode(TILE.0 / 2, 2, &vec![0; TILE.0 * TILE.1 / 2], coding);
    assert!(camera(&tiled_arw(&[two])).is_none(), "tiles of other than 2 by 2 blocks");
}
