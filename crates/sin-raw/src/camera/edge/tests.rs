use super::*;
use crate::scene::BAYER;

const SIZE: (usize, usize) = (120, 40);

/// A sensor whose readings vary, `last` giving those of its last columns
/// by the place and what would be there.
fn sensor(columns: usize, last: impl Fn(usize, u16) -> u16) -> Readings {
    let varied = |x: usize, y: usize| u16::try_from((x * 37 + y * 91) % 1000 + 200).unwrap_or(0);
    let reading = |at: usize| {
        let (x, y) = (at % SIZE.0, at / SIZE.0);
        if x + columns < SIZE.0 { varied(x, y) } else { last(at, varied(x, y)) }
    };
    let samples = (0..SIZE.0 * SIZE.1).map(reading).collect();
    Readings::new(SIZE, BAYER, samples).expect("a sensor")
}

fn width_left(readings: Readings) -> usize {
    trimmed(readings).expect("some left").width
}

#[test]
fn a_sensor_that_saw_light_all_over_is_left_whole() {
    assert_eq!(width_left(sensor(0, |_, reading| reading)), SIZE.0);
}

#[test]
fn covered_columns_on_the_right_are_cut_off() {
    assert_eq!(width_left(sensor(2, |at, _| 64 + u16::from(at % 7 == 0))), SIZE.0 - 2);
    assert_eq!(width_left(sensor(3, |_, _| 64)), SIZE.0 - 4, "the filter keeps its place");
}

#[test]
fn columns_that_only_repeat_those_before_are_cut_off() {
    let whole = sensor(0, |_, reading| reading);
    let repeated = sensor(2, |at, _| whole.samples[at - 2]);
    assert_eq!(width_left(repeated), SIZE.0 - 2);
}

#[test]
fn a_still_column_with_light_beyond_it_stays() {
    let last = SIZE.0 - 1;
    let one = sensor(4, |at, reading| if at % SIZE.0 < last - 1 { 64 } else { reading });
    assert_eq!(width_left(one), SIZE.0);
}
