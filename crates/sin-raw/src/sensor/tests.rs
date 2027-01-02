use super::*;
use crate::fixture::{Dng, RGGB, Tiff, Value};
use crate::ljpeg::tests::{Coding, PLAIN, encode};
use crate::scene::BAYER;
use crate::tiff::directories;

fn sensor(dng: &Dng) -> Option<Sensor> {
    let bytes = dng.bytes();
    let found = directories(&bytes)?;
    let raw = raw_directory(&found)?;
    read(&bytes, raw.order(), raw)
}

fn levels(dng: Dng, black: u16, white: u32) -> Dng {
    dng.with(BLACK_LEVEL, Value::Shorts(vec![black]), false).with(
        WHITE_LEVEL,
        Value::Longs(vec![white]),
        false,
    )
}

#[test]
fn samples_become_light_between_black_and_white() {
    let dng = levels(Dng::bayer(4, 1, RGGB, &[1000, 5000, 3000, 0]), 1000, 5000);
    let sensor = sensor(&dng).expect("reads");
    assert_eq!((sensor.width, sensor.height), (4, 1));
    assert_eq!(sensor.layout, Layout::Filtered(BAYER));
    assert_eq!(sensor.light, [0.0, 1.0, 0.5, 0.0]);
}

#[test]
fn bytes_packed_bits_and_either_order_are_read() {
    let eight = Dng { pieces: vec![vec![0, 255, 51, 102]], ..Dng::bayer(2, 2, RGGB, &[]) };
    let eight = levels(eight.with(BITS, Value::Shorts(vec![8]), false), 0, 255);
    assert_eq!(sensor(&eight).expect("reads").light, [0.0, 1.0, 0.2, 0.4]);
    let packed = Dng {
        pieces: vec![vec![0xFF, 0xF0, 0x00, 0x80, 0x0F, 0xFF]],
        ..Dng::bayer(4, 1, RGGB, &[])
    };
    let packed = levels(packed.with(BITS, Value::Shorts(vec![12]), false), 0, 4095);
    let light = sensor(&packed).expect("reads").light;
    assert_eq!(
        light.iter().map(|v| (v * 4095.0).round()).collect::<Vec<_>>(),
        [4095.0, 0.0, 2048.0, 4095.0]
    );
    let big = Dng {
        big: true,
        pieces: vec![vec![0x80, 0x00, 0xFF, 0xFF]],
        ..Dng::bayer(2, 1, RGGB, &[])
    };
    assert_eq!(sensor(&big).expect("reads").light, [32768.0 / 65535.0, 1.0]);
}

#[test]
fn a_linear_raw_has_three_colours_at_every_pixel() {
    let dng = Dng::bayer(2, 1, RGGB, &[0, 65535, 0, 65535, 65535, 65535])
        .with(PHOTOMETRIC, Value::Shorts(vec![34892]), false)
        .with(SAMPLES, Value::Shorts(vec![3]), false);
    let sensor = sensor(&dng).expect("reads");
    assert_eq!((sensor.layout, sensor.width), (Layout::Linear, 2));
    assert_eq!(sensor.light, [0.0, 1.0, 0.0, 1.0, 1.0, 1.0]);
}

/// A sensor's samples counting up, `width` across.
fn counting(width: usize, height: usize) -> Vec<u16> {
    (0..width * height).map(|v| u16::try_from(v * 1000).expect("small")).collect()
}

fn tiles(dng: Dng, wide: u32, long: u32, pieces: Vec<Vec<u8>>) -> Dng {
    let dng = Dng { tiled: true, pieces, ..dng };
    dng.with(TILE_WIDTH, Value::Longs(vec![wide]), false).with(
        TILE_LENGTH,
        Value::Longs(vec![long]),
        false,
    )
}

/// The samples of the tile at `(left, top)`, padded past the edge.
fn tile(
    all: &[u16],
    width: usize,
    (left, top): (usize, usize),
    (wide, long): (usize, usize),
) -> Vec<u16> {
    (top..top + long)
        .flat_map(|y| {
            (left..left + wide).map(move |x| if x < width { all[y * width + x] } else { 0 })
        })
        .collect()
}

#[test]
fn tiles_stored_as_they_are_or_as_lossless_jpeg_make_one_picture() {
    let all = counting(6, 4);
    let places = [(0, 0), (4, 0), (0, 2), (4, 2)];
    let plain = places
        .iter()
        .map(|&at| tile(&all, 6, at, (4, 2)).iter().flat_map(|v| v.to_le_bytes()).collect());
    let plain = tiles(Dng::bayer(6, 4, RGGB, &[]), 4, 2, plain.collect());
    // WHY: packed as DNG converters do: two samples to a pixel, half as wide
    let packed = places.iter().map(|&at| encode(2, 2, &tile(&all, 6, at, (4, 2)), PLAIN)).collect();
    let packed = tiles(Dng::bayer(6, 4, RGGB, &[]), 4, 2, packed).with(
        COMPRESSION,
        Value::Shorts(vec![7]),
        false,
    );
    let expected: Vec<f32> = all.iter().map(|&v| f32::from(v) / 65535.0).collect();
    assert_eq!(sensor(&plain).expect("reads").light, expected);
    assert_eq!(sensor(&packed).expect("reads").light, expected);
}

#[test]
fn strips_of_lossless_jpeg_are_read_in_turn() {
    let all = counting(4, 3);
    let strips = vec![
        encode(4, 1, &all[..8], PLAIN),
        encode(4, 1, &all[8..], Coding { predictor: 7, ..PLAIN }),
    ];
    let dng = Dng { pieces: strips, ..Dng::bayer(4, 3, RGGB, &[]) }
        .with(COMPRESSION, Value::Shorts(vec![7]), false)
        .with(ROWS_PER_STRIP, Value::Longs(vec![2]), false);
    let light = sensor(&dng).expect("reads").light;
    assert_eq!(light, all.iter().map(|&v| f32::from(v) / 65535.0).collect::<Vec<_>>());
}

#[test]
fn only_the_active_area_is_kept_with_its_black_levels_and_table() {
    let dng = Dng::bayer(4, 3, RGGB, &[9, 9, 9, 9, 9, 1, 2, 9, 9, 3, 50, 9])
        .with(ACTIVE_AREA, Value::Longs(vec![1, 1, 3, 3]), false)
        .with(BLACK_REPEAT, Value::Shorts(vec![1, 2]), false)
        .with(BLACK_LEVEL, Value::Rationals(vec![(1, 1), (0, 1)]), false)
        .with(LINEARIZATION, Value::Shorts(vec![0, 11, 21, 31]), false)
        .with(WHITE_LEVEL, Value::Shorts(vec![41]), false);
    let sensor = sensor(&dng).expect("reads");
    assert_eq!((sensor.width, sensor.height), (2, 2));
    // WHY: 1 -> 11 less 1 is a quarter, 2 -> 21 a half, 3 -> 31 less 1; 50 takes the last
    assert_eq!(sensor.light, [0.25, 21.0 / 41.0, 0.75, 31.0 / 41.0]);
}

#[test]
fn a_linear_raw_is_cut_to_its_active_area_with_a_black_level_for_each_colour() {
    let reading = |x: u16, y: u16, c: u16| y * 100 + x * 10 + c;
    let places = |width: u16, height: u16| {
        let across = move |y| (0..width).flat_map(move |x| (0..3).map(move |c| (x, y, c)));
        (0..height).flat_map(across)
    };
    let samples: Vec<u16> = places(5, 4).map(|(x, y, c)| reading(x, y, c)).collect();
    let dng = Dng::bayer(5, 4, RGGB, &samples)
        .with(PHOTOMETRIC, Value::Shorts(vec![34892]), false)
        .with(SAMPLES, Value::Shorts(vec![3]), false)
        .with(ACTIVE_AREA, Value::Longs(vec![1, 1, 3, 4]), false)
        .with(BLACK_REPEAT, Value::Shorts(vec![1, 2]), false)
        .with(BLACK_LEVEL, Value::Shorts(vec![0, 1, 2, 3, 4, 5]), false)
        .with(WHITE_LEVEL, Value::Shorts(vec![1000]), false);
    let sensor = sensor(&dng).expect("reads");
    assert_eq!((sensor.width, sensor.height), (3, 2));
    let lit = |(x, y, c)| {
        let black = f32::from(x % 2 * 3 + c);
        (f32::from(reading(x + 1, y + 1, c)) - black) / (1000.0 - black)
    };
    assert_eq!(sensor.light, places(3, 2).map(lit).collect::<Vec<_>>());
}

#[test]
fn an_active_area_that_is_everything_or_nothing_is_ignored() {
    for area in [vec![0, 0, 1, 2], vec![1, 1, 0, 0], vec![0, 0, 9, 9]] {
        let dng = Dng::bayer(2, 1, RGGB, &[0, 65535]).with(ACTIVE_AREA, Value::Longs(area), false);
        assert_eq!(sensor(&dng).expect("reads").width, 2);
    }
}

#[test]
fn what_is_not_read_here_is_refused() {
    let good = Dng::bayer(2, 2, RGGB, &[0; 4]);
    let raw = |tag: u16, value: Value| good.clone().with(tag, value, false);
    let refused = [
        raw(COMPRESSION, Value::Shorts(vec![8])),
        raw(33421, Value::Shorts(vec![3, 3])),
        raw(33422, Value::Bytes(vec![0, 1, 3, 2])),
        raw(33422, Value::Bytes(vec![0, 1])),
        raw(BITS, Value::Shorts(vec![20])),
        raw(SAMPLES, Value::Shorts(vec![2])),
        raw(WIDTH, Value::Longs(vec![0])),
        raw(WIDTH, Value::Longs(vec![100_000])).with(HEIGHT, Value::Longs(vec![100_000]), false),
        raw(BLACK_REPEAT, Value::Shorts(vec![1, 2, 3])),
        Dng { pieces: vec![vec![1, 2, 3]], ..raw(COMPRESSION, Value::Shorts(vec![7])) },
    ];
    for dng in refused {
        assert_eq!(sensor(&dng), None, "{:?}", dng.raw);
    }
}

#[test]
fn data_that_is_not_there_is_refused_or_read_as_nought() {
    let good = Dng::bayer(2, 2, RGGB, &[0; 4]);
    let past_the_end = good.clone().with(STRIP_BYTES, Value::Longs(vec![1_000_000]), false);
    assert_eq!(sensor(&past_the_end), None);
    let short = Dng { pieces: vec![vec![0, 0]], ..good.clone() };
    assert_eq!(sensor(&short), None, "half the data is missing");
    let rows = Value::Longs(vec![1]);
    let short_rows =
        Dng { pieces: vec![vec![0; 6], vec![0; 2]], ..good }.with(ROWS_PER_STRIP, rows, false);
    let light = sensor(&short_rows).map(|sensor| sensor.light);
    assert_eq!(light, Some(vec![0.0; 4]), "what is missing reads as nought");
}

#[test]
fn the_sensor_directory_is_the_full_size_one() {
    let mut file = Tiff::new(false);
    let preview = file.directory(
        &[(NEW_SUBFILE, Value::Longs(vec![1])), (PHOTOMETRIC, Value::Shorts(vec![32803]))],
        0,
    );
    let full = file
        .directory(&[(PHOTOMETRIC, Value::Shorts(vec![32803])), (WIDTH, Value::Longs(vec![7]))], 0);
    let main = file.directory(
        &[(PHOTOMETRIC, Value::Shorts(vec![2])), (330, Value::Longs(vec![preview, full]))],
        0,
    );
    let bytes = file.finished(main);
    let found = directories(&bytes).expect("a tiff");
    assert_eq!(raw_directory(&found).and_then(|ifd| ifd.number_at(WIDTH, 0)), Some(7));
    assert!(raw_directory(&found[..2]).is_none());
}

#[test]
fn readings_are_cut_with_their_filter_and_turned_into_light() {
    let samples: Vec<u16> = (0..24).collect();
    let readings = Readings::new((6, 4), BAYER, samples).expect("readings");
    assert!(Readings::new((6, 4), BAYER, vec![0; 23]).is_none());
    let cut = readings.clone().cropped((1, 1), (4, 2)).expect("inside");
    assert_eq!(cut.pattern, Pattern::Bayer([[2, 1], [1, 0]]));
    assert_eq!(cut.samples, vec![7, 8, 9, 10, 13, 14, 15, 16]);
    assert!(readings.clone().cropped((4, 0), (4, 2)).is_none(), "past the edge");
    assert_eq!(readings.clone().cropped((0, 0), (6, 4)), Some(readings.clone()));
    let sensor = readings.sensor([2.0, 0.0, 22.0], 22.0);
    assert_eq!(sensor.layout, Layout::Filtered(BAYER));
    assert_eq!(&sensor.light[..3], &[0.0, 1.0 / 22.0, 0.0], "red below its black is nought");
    assert_eq!(sensor.light[1 + 6], 0.0, "blue is all black here");
}

#[test]
fn the_sensor_is_full_where_readings_pile_up_at_the_top() {
    let ramp = |top: u16| -> Vec<u16> {
        (0..200_000_u32).map(|i| u16::try_from(i % u32::from(top)).unwrap_or(0)).collect()
    };
    let readings = |samples| Readings::new((400, 500), BAYER, samples).expect("readings");
    assert_eq!(readings(ramp(3000)).white(12), 4095.0, "an even spread is no pile");
    let mut clipped = ramp(3000);
    clipped[..4000].fill(3500);
    assert_eq!(readings(clipped.clone()).white(12), 3500.0);
    let mut stuck = ramp(3000);
    stuck[..6].fill(4095);
    assert_eq!(readings(stuck).white(12), 4095.0, "a few stuck pixels are no pile");
    clipped[4000..4100].fill(4000);
    assert_eq!(readings(clipped).white(12), 3500.0, "a small pile above a big one is passed over");
}
