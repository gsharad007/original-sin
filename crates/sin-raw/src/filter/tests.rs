use super::*;
use crate::fixture::{Dng, Value};
use crate::tiff::directories;

/// The filter of a Fujifilm X-E1, row by row.
pub(crate) const XTRANS: [[u8; 6]; 6] = [
    [0, 1, 0, 2, 1, 2],
    [1, 2, 1, 1, 0, 1],
    [1, 0, 1, 1, 2, 1],
    [2, 1, 2, 0, 1, 0],
    [1, 0, 1, 1, 2, 1],
    [1, 2, 1, 1, 0, 1],
];

fn tagged(repeat: [u16; 2], colours: Vec<u8>) -> Option<Pattern> {
    let bytes = Dng::bayer(2, 2, [0, 1, 1, 2], &[0; 4])
        .with(REPEAT, Value::Shorts(repeat.to_vec()), false)
        .with(COLOURS, Value::Bytes(colours), false)
        .bytes();
    Pattern::tagged(directories(&bytes)?.iter().find(|ifd| ifd.has(COLOURS))?)
}

#[test]
fn each_colour_repeats_across_and_down() {
    let bayer = Pattern::Bayer([[0, 1], [1, 2]]);
    assert_eq!([(0, 0), (1, 0), (2, 3), (3, 3)].map(|(x, y)| bayer.colour(x, y)), [0, 1, 1, 2]);
    let trans = Pattern::XTrans(XTRANS);
    assert_eq!([(0, 0), (4, 1), (6, 6), (9, 0)].map(|(x, y)| trans.colour(x, y)), [0, 0, 0, 2]);
}

#[test]
fn a_part_of_the_sensor_sees_the_same_colours_as_the_whole() {
    for pattern in [Pattern::Bayer([[1, 2], [0, 1]]), Pattern::XTrans(XTRANS)] {
        let part = pattern.from((7, 3));
        for (x, y) in (0..12).flat_map(|x| (0..12).map(move |y| (x, y))) {
            assert_eq!(part.colour(x, y), pattern.colour(x + 7, y + 3), "{x} {y}");
        }
    }
}

#[test]
fn every_block_sees_all_three_colours() {
    for pattern in [Pattern::Bayer([[1, 2], [0, 1]]), Pattern::XTrans(XTRANS)] {
        let block = pattern.block();
        for (left, top) in [(0, 0), (block, 0), (0, block), (block, block)] {
            let mut seen = [0; 3];
            for (x, y) in (0..block).flat_map(|x| (0..block).map(move |y| (x, y))) {
                seen[pattern.colour(left + x, top + y)] += 1;
            }
            assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
        }
    }
}

#[test]
fn a_filter_is_read_from_its_tags_when_it_is_one_known() {
    assert_eq!(tagged([2, 2], vec![2, 1, 1, 0]), Some(Pattern::Bayer([[2, 1], [1, 0]])));
    let colours = XTRANS.as_flattened().to_vec();
    assert_eq!(tagged([6, 6], colours.clone()), Some(Pattern::XTrans(XTRANS)));
    assert_eq!(tagged([2, 2], colours), None, "more colours than it says");
    assert_eq!(tagged([4, 4], vec![1; 16]), None, "an unknown filter");
    assert_eq!(tagged([2, 2], vec![0, 1, 1, 3]), None, "a fourth colour");
}
