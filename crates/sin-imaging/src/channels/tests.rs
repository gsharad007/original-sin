use super::{between, paired};

#[test]
fn pairs_each_channel_with_its_own() {
    assert_eq!(paired([1, 2, 3], [10, 20, 30], |a, b| a + b), [11, 22, 33]);
}

#[test]
fn goes_the_share_of_the_way() {
    assert_eq!(between([0.0, 10.0], [10.0, 0.0], 0.25), [2.5, 7.5]);
}
