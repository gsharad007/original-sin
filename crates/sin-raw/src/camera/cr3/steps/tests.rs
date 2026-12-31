use super::super::codes::tests::{put, unsigned};
use super::super::lines::tests::coded;
use super::*;
use crate::bits::writer::Writer;

/// A tile's steps as the camera writes them, for planes of a size.
pub(crate) fn written(numbers: &[i32], across: usize) -> Vec<u8> {
    let numbers: Vec<i32> = numbers.iter().map(|number| number - FROM).collect();
    coded(&numbers, LIMITS, (Kind::Unrun, across.div_ceil(ACROSS)))
}

#[test]
fn six_numbers_on_the_step_is_twice_as_wide() {
    assert_eq!([4, 5, 6, 10, 16].map(step), [1, 1, 1, 2, 4]);
    assert!((6..60).all(|number| step(number + 6).abs_diff(step(number) * 2) <= 1));
    assert_eq!((step(-3), step(500)), (step(0), step(96)), "within its range");
}

#[test]
fn a_tiles_steps_serve_each_level() {
    // WHY: four rows of steps, two across, for planes of 16 by 8
    let numbers = [10, 16, 10, 16, 16, 22, 28, 34];
    let steps = Steps::read(&written(&numbers, 16), (16, 8), 3).expect("steps");
    let row = |level: usize, y: usize| (steps.row(level, y).0.to_vec(), steps.row(level, y).1);
    assert_eq!(row(2, 0), (vec![2, 4], 4), "half the plane, a row for each two");
    assert_eq!(row(2, 3), (vec![16, 32], 4));
    assert_eq!(row(1, 1), (vec![8, 16], 2), "a quarter, by the mean of two rows");
    assert_eq!(row(0, 0), (vec![step(16), step(22)], 1), "an eighth, by that of four");
    assert!(Steps::read(&[], (16, 8), 3).is_none());
}

#[test]
fn rows_past_the_end_take_the_last_ones_steps() {
    assert_eq!(merged(&[10, 16, 28], 1, 1), [step(13), step(28)]);
    assert_eq!(merged(&[10, 16, 28], 1, 2), [step(20)]);
    assert_eq!(merged(&[i32::MAX, i32::MAX, i32::MIN], 1, 1), [step(96), step(0)], "at the widest");
}

#[test]
fn a_line_is_as_many_steps_as_its_numbers_say() {
    let steps = Steps::read(&written(&[10, 16, 10, 16], 16), (16, 4), 1).expect("steps");
    let times = |step: Step, shared: Option<(&Steps, usize)>| {
        let mut line = [1, 1, -1, 1, 1, 1, 1, 2];
        Stepped::new(step, shared).times(0, &mut line);
        line
    };
    let half_more = Step::Shared { times: 12, plus: 1 };
    assert_eq!(times(half_more, Some((&steps, 0))), [4, 4, -4, 4, 7, 7, 7, 14]);
    let own = Step::Own { start: 10, changing: false };
    assert_eq!(times(own, None), [2, 2, -2, 2, 2, 2, 2, 4]);
    assert_eq!(times(Step::Shared { times: 8, plus: 0 }, None), [1, 1, -1, 1, 1, 1, 1, 2]);
}

#[test]
fn a_bands_own_step_may_change_from_line_to_line() {
    let (mut writer, mut size) = (Writer::default(), Size::new(LIMITS));
    for change in [0, 6, -12] {
        put(&mut writer, size, unsigned(change));
        size.learn(unsigned(change));
    }
    let bytes = writer.bytes();
    let widths = |changing: bool| {
        let mut bits = Reader::new(&bytes);
        let mut stepped = Stepped::new(Step::Own { start: 16, changing }, None);
        [0, 1, 2].map(|y| {
            stepped.change(&mut bits);
            let mut line = [1];
            stepped.times(y, &mut line);
            line[0]
        })
    };
    assert_eq!((widths(true), widths(false)), ([4, 8, 2], [4, 4, 4]));
}
