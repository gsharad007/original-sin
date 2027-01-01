//! Damaged and hostile HEIC files. A release build stops the app at a panic,
//! so each has to be read or refused, soon and in little memory.

use std::panic::catch_unwind;

use super::{decode, exact};

const TURNED: &[u8] = include_bytes!("../../tests/fixtures/turned.heic");
/// A 64 x 128 gradient coded as two slices: red rises to the right, green
/// down and blue up.
const SLICED: &[u8] = include_bytes!("../../tests/fixtures/sliced.heic");

/// Bytes of the turned photo which, changed so, stopped zune-heic 0.5.1 as
/// published, and what it stopped at.
const STOPPED: [(&str, &[(usize, u8)]); 10] = [
    ("a picture of half a coding block", &[(295, 49)]),
    ("transform blocks as large as coding blocks", &[(301, 248)]),
    ("coding blocks of a size there is not", &[(300, 74), (305, 200)]),
    ("blocks of 2 to the 255 and more", &[(292, 255), (293, 255), (294, 255), (295, 255)]),
    ("more bits than the reader holds", &[(295, 253)]),
    ("a value past 8 bits", &[(326, 0)]),
    ("a picture before what says its size", &[(277, 59), (298, 241), (324, 69)]),
    ("a quantiser far out of range", &[(460, 3), (528, 140)]),
    ("a row that does not end where it should", &[(329, 117)]),
    ("a number of too many bits", &[(296, 38)]),
];

#[test]
fn damaged_photos_do_not_stop_the_app() {
    for (fault, changes) in STOPPED {
        let mut bytes = TURNED.to_vec();
        for &(at, byte) in changes {
            bytes[at] = byte;
        }
        assert!(catch_unwind(|| exact(&bytes)).is_ok(), "{fault}");
        assert!(catch_unwind(|| decode(&bytes)).is_ok(), "{fault}, then the fallback");
    }
}

#[test]
fn a_box_that_leads_back_to_an_earlier_one_is_refused() {
    let mut bytes = [TURNED, b"\0\0\0\x08free", b"\0\0\0\x01back"].concat();
    bytes.extend((u64::MAX - 7).to_be_bytes());
    assert!(exact(&bytes).is_none());
    assert!(catch_unwind(|| decode(&bytes)).is_ok(), "then the fallback");
}

#[test]
fn a_few_bytes_cannot_ask_for_gigabytes() {
    let mut bytes = TURNED.to_vec();
    let sizes: Vec<usize> =
        (0..bytes.len() - 16).filter(|&at| bytes[at..].starts_with(b"ispe")).collect();
    assert_eq!(sizes.len(), 1);
    for at in sizes {
        bytes[at + 8..at + 16].copy_from_slice(&[0, 0, 0xFF, 0, 0, 0, 0xFF, 0]);
    }
    assert!(exact(&bytes).is_none());
}

#[test]
fn photos_of_several_slices_are_left_to_the_decoder_that_gets_them_right() {
    assert!(exact(SLICED).is_none());
    let image = decode(SLICED).expect("the fallback reads them").to_rgb8();
    assert_eq!(image.dimensions(), (64, 128));
    let far = |(x, y, found): (u32, u32, &image::Rgb<u8>)| {
        let wanted = [x * 4, y * 2, 255 - y * 2];
        found.0.iter().zip(wanted).map(|(&found, wanted)| u32::from(found).abs_diff(wanted)).max()
    };
    let worst = image.enumerate_pixels().filter_map(far).max();
    assert!(worst.is_some_and(|levels| levels <= 16), "{worst:?} levels off");
}
