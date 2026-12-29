use super::super::codes::Codes;
use super::super::codes::tests::Wanted;
use super::*;

const LIMITS: Limits = Limits { noughts: 41, whole: 21, size: 15 };

/// Rows of numbers as the camera codes them.
pub(crate) fn coded(numbers: &[i32], limits: Limits, (kind, width): (Kind, usize)) -> Vec<u8> {
    let mut lines = Lines::new(Wanted::new(numbers), limits, (kind, width));
    for row in numbers.chunks(width) {
        assert_eq!(lines.next(), row, "the encoder decodes what it writes");
    }
    lines.codes.writer.bytes()
}

fn decoded(data: &[u8], (kind, width): (Kind, usize), rows: usize) -> Vec<i32> {
    let mut lines = Lines::new(Codes::new(data), LIMITS, (kind, width));
    (0..rows).flat_map(|_| lines.next().to_vec()).collect()
}

#[test]
fn numbers_of_every_sort_come_back_whichever_way_they_are_coded() {
    let jump = |at: u32| i32::from(at.wrapping_mul(2_654_435_761).to_be_bytes()[0]) - 128;
    let slope: Vec<i32> = (0..200).map(|at| at % 20 * 7 + at / 20 * 3).collect();
    let still = vec![5; 200];
    let sparse: Vec<i32> = (0..200).map(|at| if at % 13 == 0 { jump(at) } else { 0 }).collect();
    let wild: Vec<i32> = (0..200).map(|at| jump(at) * 2000).collect();
    for numbers in [slope, still, sparse, wild, vec![0; 200]] {
        for kind in [Kind::Foretold, Kind::Unrun, Kind::Plain] {
            let data = coded(&numbers, LIMITS, (kind, 20));
            assert_eq!(decoded(&data, (kind, 20), 10), numbers, "{kind:?}");
        }
    }
}

#[test]
fn what_stays_the_same_takes_hardly_any_room() {
    let still = [vec![5; 1000], vec![0; 1000]];
    let bytes = |kind| still.each_ref().map(|numbers| coded(numbers, LIMITS, (kind, 100)).len());
    assert!(bytes(Kind::Foretold).iter().all(|&length| length < 40));
    assert!(bytes(Kind::Unrun).iter().all(|&length| length > 100), "a bit each at least");
    assert!(bytes(Kind::Plain)[1] < 40);
}
