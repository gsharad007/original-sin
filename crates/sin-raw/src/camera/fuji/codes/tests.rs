use super::*;

fn foretold(value: i32, falling: bool) -> Foretold {
    Foretold { value, falling, depth: 12, size: 3 }
}

#[test]
fn even_codes_step_on_and_odd_ones_back() {
    assert_eq!(
        [0, 2, 6].map(|code| foretold(100, false).with(code)),
        [(100, 0), (101, 1), (103, 3)]
    );
    assert_eq!([1, 3].map(|code| foretold(100, false).with(code)), [(99, 1), (98, 2)]);
    assert_eq!([2, 3].map(|code| foretold(100, true).with(code)), [(99, 1), (102, 2)]);
}

#[test]
fn steps_past_either_end_come_round_to_the_other() {
    assert_eq!(foretold(4095, false).with(4), (1, 2));
    assert_eq!(foretold(0, false).with(1), (4095, 1));
}

#[test]
fn a_code_is_noughts_then_a_few_bits_or_follows_whole() {
    let short = [0b0010_1100];
    assert_eq!(Reader::new(&short).next((0, 0), foretold(0, false)), 2 << 3 | 0b011);
    let long = [0, 0, 0, 0, 0b0001_0000, 0b0000_0101];
    assert_eq!(foretold(0, false).whole(), 35);
    assert_eq!(Reader::new(&long).next((0, 0), foretold(0, false)), 6, "twelve bits, and one more");
}

#[test]
fn places_are_told_apart_by_how_much_changes_and_which_way() {
    assert_eq!(kind([0, 0]), 0);
    assert_eq!([1, 0x12, 0x43, 0x114].map(|change| kind([0, change])), [1, 2, 3, 4]);
    assert_eq!((kind([0x114, 0x114]), kind([-1, 0])), (40, -9));
}

#[test]
fn a_pace_follows_the_steps_and_forgets_the_oldest() {
    let mut pace = Pace { sum: 256, count: 1 };
    assert_eq!(pace.size(), 8);
    (0..1000).for_each(|_| pace.add(4));
    assert_eq!(pace.size(), 2, "steps of four take two bits and a nought or so");
    assert!(pace.count <= MOST_COUNTED);
}
