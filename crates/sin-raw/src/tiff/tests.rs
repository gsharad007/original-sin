use super::*;
use crate::fixture::{Tiff, Value};

/// A file with one directory of these tags.
fn one(big: bool, entries: &[(u16, Value)]) -> Vec<u8> {
    let mut file = Tiff::new(big);
    let at = file.directory(entries, 0);
    file.finished(at)
}

/// One tag of every kind, in a file of either order.
fn every_kind(big: bool) -> Vec<u8> {
    let entries = [
        (1, Value::Bytes(vec![7, 8])),
        (2, Value::Shorts(vec![300, 65535])),
        (3, Value::Longs(vec![70_000])),
        (4, Value::Rationals(vec![(3, 2), (1, 0)])),
        (5, Value::SignedShorts(vec![-2, 9])),
        (6, Value::SignedLongs(vec![-70_000, 5])),
        (7, Value::SignedRationals(vec![(-3, 4)])),
        (8, Value::Floats(vec![2.5])),
        (9, Value::Doubles(vec![-0.25, 6.0])),
        (10, Value::Undefined(vec![1, 2, 3, 4, 5])),
    ];
    one(big, &entries)
}

#[test]
fn whole_numbers_are_read_in_either_order() {
    for big in [false, true] {
        let bytes = every_kind(big);
        let ifd = &directories(&bytes).expect("a tiff")[0];
        assert_eq!(ifd.order(), if big { Order::Big } else { Order::Little });
        assert_eq!((ifd.numbers(1), ifd.numbers(2)), (Some(vec![7, 8]), Some(vec![300, 65535])));
        assert_eq!((ifd.number_at(3, 0), ifd.number_at(3, 1)), (Some(70_000), None));
        assert_eq!(ifd.numbers(8), Some(vec![2]), "a float, rounded down");
        // Below nought, or a fraction over nought, is no whole number.
        for tag in [4, 5, 6, 7, 9] {
            assert_eq!(ifd.numbers(tag), None, "tag {tag}");
        }
        assert_eq!(ifd.bytes(10), Some(&[1, 2, 3, 4, 5][..]));
        assert!(ifd.has(10) && !ifd.has(99));
        assert_eq!((ifd.numbers(99), ifd.reals(99), ifd.bytes(99)), (None, None, None));
    }
}

#[test]
fn real_numbers_are_read_in_either_order() {
    for big in [false, true] {
        let bytes = every_kind(big);
        let ifd = &directories(&bytes).expect("a tiff")[0];
        assert_eq!(ifd.reals(2), Some(vec![300.0, 65535.0]));
        assert_eq!(ifd.reals(4), None, "a fraction over nought");
        assert_eq!(ifd.reals(5), Some(vec![-2.0, 9.0]));
        assert_eq!(ifd.reals(6), Some(vec![-70_000.0, 5.0]));
        assert_eq!(ifd.reals(7), Some(vec![-0.75]));
        assert_eq!(ifd.reals(8), Some(vec![2.5]));
        assert_eq!(ifd.reals(9), Some(vec![-0.25, 6.0]));
    }
}

#[test]
fn text_and_signed_bytes_are_no_numbers() {
    // The fuzzer found these sent reading a number round in a loop.
    let entries =
        [(1, Value::Other(2, 4, b"abc\0".to_vec())), (2, Value::Other(6, 1, vec![0xFF, 0, 0, 0]))];
    let bytes = one(false, &entries);
    let ifd = &directories(&bytes).expect("a tiff")[0];
    for tag in [1, 2] {
        assert_eq!((ifd.numbers(tag), ifd.reals(tag)), (None, None), "tag {tag}");
    }
}

#[test]
fn signed_numbers_at_or_above_nought_are_whole_numbers() {
    let bytes = one(false, &[(1, Value::SignedShorts(vec![4])), (2, Value::SignedLongs(vec![6]))]);
    let ifd = &directories(&bytes).expect("a tiff")[0];
    assert_eq!((ifd.numbers(1), ifd.numbers(2)), (Some(vec![4]), Some(vec![6])));
}

#[test]
fn the_chain_and_sub_directories_are_all_found_once() {
    let mut file = Tiff::new(false);
    let sub = file.directory(&[(1, Value::Shorts(vec![3]))], 0);
    let last = file.directory(&[(1, Value::Shorts(vec![2]))], 0);
    let first = file
        .directory(&[(1, Value::Shorts(vec![1])), (SUB_IFDS, Value::Longs(vec![sub, sub]))], last);
    let bytes = file.finished(first);
    let found: Vec<_> =
        directories(&bytes).expect("a tiff").iter().map(|ifd| ifd.number_at(1, 0)).collect();
    assert_eq!(found, [Some(1), Some(3), Some(2)]);
}

#[test]
fn a_directory_pointing_at_itself_is_read_once() {
    let mut file = Tiff::new(true);
    let at = file.directory(&[(1, Value::Shorts(vec![1]))], 0);
    let mut bytes = file.finished(at);
    let next = bytes.len() - 4;
    bytes[next..].copy_from_slice(&at.to_be_bytes());
    assert_eq!(directories(&bytes).expect("a tiff").len(), 1);
}

#[test]
fn values_past_the_end_and_unknown_types_are_left_out() {
    let entries = [
        (1, Value::Other(4, 1_000_000, vec![0, 0, 0, 0])),
        (2, Value::Other(99, 1, vec![1, 0, 0, 0])),
        (3, Value::Shorts(vec![5])),
    ];
    let bytes = one(false, &entries);
    let ifd = &directories(&bytes).expect("a tiff")[0];
    assert!(!ifd.has(1) && !ifd.has(2));
    assert_eq!(ifd.number_at(3, 0), Some(5));
}

#[test]
fn what_is_not_a_tiff_or_is_cut_short_finds_nothing() {
    assert!(directories(b"GIF89a").is_none());
    assert!(directories(b"II").is_none());
    assert_eq!(directories(b"II\x2a\0\xff\0\0\0").map(|found| found.len()), Some(0));
    let mut too_many = b"II\x2a\0\x08\0\0\0".to_vec();
    too_many.extend(2000_u16.to_le_bytes());
    assert_eq!(directories(&too_many).map(|found| found.len()), Some(0));
}

#[test]
fn no_more_than_so_many_directories_are_followed() {
    let mut file = Tiff::new(false);
    let mut next = 0;
    for index in 0..100 {
        next = file.directory(&[(1, Value::Shorts(vec![index]))], next);
    }
    let bytes = file.finished(next);
    assert_eq!(directories(&bytes).expect("a tiff").len(), MOST_DIRECTORIES);
}
