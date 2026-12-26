use super::super::lines::tests::coded;
use super::super::steps::tests::written;
use super::super::tests::{CodedHeader, EDGE, cr3, sensor};
use super::super::wavelet::tests::apart;
use super::*;
use crate::scene::{LONG, WIDE, jpeg_miss};
use sin_cast::SaturatingFrom;

/// How wide the sensor is, its covered columns too.
const WIDTH: usize = WIDE + EDGE;
const BITS: u8 = 14;
/// A band's marks in the newer way of writing lengths.
const NEWER: u8 = 0x10;

/// One place's numbers of the filter's block in a part of the sensor.
fn plane_of(samples: &[u16], (left, top): Size, (wide, tall): Size) -> Vec<i32> {
    let at = |x: usize, y: usize| samples[(top + y * 2) * WIDTH + left + x * 2];
    let places = (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y)));
    places.map(|(x, y)| i32::from(at(x, y)) - (1 << (BITS - 1))).collect()
}

fn marked(mark: u8, words: &[u32]) -> Vec<u8> {
    let body = words.iter().flat_map(|word| word.to_be_bytes());
    [0xff, mark, 0, u8::saturating_from(words.len() * 4)].into_iter().chain(body).collect()
}

fn long(bytes: &[u8]) -> u32 {
    u32::saturating_from(bytes.len())
}

/// A tile's list of lengths and its data, from its steps and its planes'
/// bands: the older way when there are no steps.
fn tile(steps: &[u8], planes: &[Vec<Vec<u8>>]) -> (Vec<u8>, Vec<u8>) {
    let data = [steps, &planes.concat().concat()].concat();
    let (kind, step) = if steps.is_empty() { (0, vec![4 << 19]) } else { (NEWER, vec![8, 0, 0]) };
    let head = [long(&data), 0, long(steps), 0];
    let mut list = marked(0x01 | kind, if steps.is_empty() { &head[..2] } else { &head });
    for bands in planes {
        list.extend(marked(0x02 | kind, &[long(&bands.concat()), 0x0800_0000]));
        let band = |band: &Vec<u8>| marked(0x03 | kind, &[&[long(band)], &step[..]].concat());
        list.extend(bands.iter().flat_map(band));
    }
    (list, data)
}

/// A file of these tiles, each a list of lengths and data.
fn file(tile_size: Size, levels: u8, tiles: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    let lists: Vec<u8> = tiles.iter().flat_map(|(list, _)| list.clone()).collect();
    let data: Vec<u8> = tiles.iter().flat_map(|(_, data)| data.clone()).collect();
    let side = u32::saturating_from;
    let header = CodedHeader {
        size: (side(WIDTH), side(LONG)),
        tile: (side(tile_size.0), side(tile_size.1)),
        marks: [BITS, 0x40, levels],
        lengths: long(&lists),
    };
    cr3(&header, &[lists, data].concat())
}

/// How far the readings of a file are, at most, from what the sensor saw.
fn farthest(bytes: &[u8]) -> u16 {
    let readings = super::super::read(bytes).expect("read").readings.samples;
    let lit: Vec<u16> = sensor().chunks(WIDTH).flat_map(|row| row[EDGE..].to_vec()).collect();
    assert_eq!(readings.len(), lit.len());
    readings.iter().zip(lit).map(|(made, was)| made.abs_diff(was)).max().expect("readings")
}

#[test]
fn a_file_without_loss_gives_back_every_reading_and_matches_its_jpeg() {
    let sensor = sensor();
    let size = (WIDTH / 2, LONG / 2);
    let plane = |corner: Size| {
        vec![coded(&plane_of(&sensor, corner, size), LIMITS, (Kind::Foretold, size.0))]
    };
    let bytes = file((WIDTH, LONG), 0, &[tile(&[], &PLACES.map(plane))]);
    assert_eq!(farthest(&bytes), 0);
    assert!(jpeg_miss(&bytes) <= 6);
}

#[test]
fn a_file_cut_into_tiles_is_put_together() {
    let (sensor, wide) = (sensor(), WIDTH / 2);
    let tiles = [0, 1].map(|index| {
        let size = (wide / 2, LONG / 2);
        let plane = |(x, y): Size| {
            let numbers = plane_of(&sensor, (index * wide + x, y), size);
            vec![coded(&numbers, LIMITS, (Kind::Foretold, size.0))]
        };
        tile(&[], &PLACES.map(plane))
    });
    assert!(jpeg_miss(&file((wide, LONG), 0, &tiles)) <= 6);
    assert!(super::super::read(&file((wide, LONG), 0, &tiles[..1])).is_none(), "a tile short");
}

/// A plane halved three times, its numbers kept in steps so wide: its
/// bands from the smallest on.
fn waves(plane: Vec<i32>, width: usize, step: i32) -> Vec<Vec<u8>> {
    let (mut low, mut wide, mut bands) = (plane, width, Vec::new());
    for _ in 0..3 {
        let [lower, across, down, both] = apart(wide, &low);
        let widths = [wide / 2, wide.div_ceil(2), wide / 2];
        let finer = [across, down, both].into_iter().zip(widths);
        bands.splice(..0, finer.map(|(band, width)| (band, (Kind::Plain, width))));
        (low, wide) = (lower, wide.div_ceil(2));
    }
    bands.insert(0, (low, (Kind::Foretold, wide)));
    let kept = |numbers: Vec<i32>| -> Vec<i32> {
        numbers.iter().map(|number| (number + step / 2).div_euclid(step)).collect()
    };
    bands.into_iter().map(|(band, shape)| coded(&kept(band), LIMITS, shape)).collect()
}

#[test]
fn a_smaller_file_kept_as_waves_comes_close_to_its_jpeg() {
    let (sensor, size) = (sensor(), (WIDTH / 2, LONG / 2));
    let steps = written(&vec![16; size.0.div_ceil(8) * size.1 / 2], size.0);
    let plane = |corner: Size| waves(plane_of(&sensor, corner, size), size.0, 4);
    let bytes = file((WIDTH, LONG), 3, &[tile(&steps, &PLACES.map(plane))]);
    let far = farthest(&bytes);
    assert!((1..=24).contains(&far), "a few steps at most: {far}");
    assert!(jpeg_miss(&bytes) <= 6);
}
