use super::*;

#[test]
fn twelve_bits_at_a_time_come_the_highest_first() {
    assert_eq!(plain(&[0xab, 0xcd, 0xef], 12, 2), Some(vec![0xabc, 0xdef]));
}

#[test]
fn words_of_four_bytes_are_read_from_their_last_byte() {
    let data = [0x12, 0xef, 0xcd, 0xab, 0x78, 0x56, 0x34];
    assert_eq!(read(&data, 12, 4), Some(vec![0xabc, 0xdef, 0x123, 0x456]));
}

#[test]
fn the_lowest_bits_can_come_first() {
    assert_eq!(low_first(&[0xbc, 0xfa, 0xde], 12, 2), Some(vec![0xabc, 0xdef]));
    assert_eq!(low_first(&[0xff, 0x7f, 0x00], 14, 1), Some(vec![0x3fff]), "and no others");
}

#[test]
fn too_little_data_is_refused() {
    assert_eq!(plain(&[0xab, 0xcd], 12, 2), None);
    assert_eq!(read(&[0xab, 0xcd], 12, 2), None);
    assert_eq!(low_first(&[0xab, 0xcd], 12, 2), None);
    assert_eq!(plain(&[], 12, usize::MAX), None);
}
