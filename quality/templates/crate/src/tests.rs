use super::add;

#[test]
fn small_counts_add() {
    assert_eq!(add(2, 3), Some(5), "2 + 3 is 5");
}

#[test]
fn a_sum_past_u32_max_is_none() {
    assert_eq!(add(u32::MAX, 1), None, "u32::MAX + 1 does not fit");
}
