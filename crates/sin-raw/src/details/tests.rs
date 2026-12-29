use super::*;
use crate::camera::cr3::tests::empty;
use crate::fixture::{Tiff, Value};
use crate::tiff::Ifd;

/// The directory a tag of another leads to.
fn led_to<'a>(details: &'a [u8], main: &Ifd<'_>, tag: u16) -> Ifd<'a> {
    let at = usize::saturating_from(main.number_at(tag, 0).expect("a lead"));
    Ifd::read(details, Order::Little, at).expect("a directory").0
}

#[test]
fn the_parts_of_a_cr3_are_joined_into_one_tiff() {
    let details = details(&empty()).expect("details");
    let found = tiff::directories(&details).expect("a TIFF");
    let [main] = &found[..] else { panic!("{} directories", found.len()) };
    assert_eq!((main.text(271), main.number_at(274, 0)), (Some("Canon Inc"), Some(1)));
    let exif = led_to(&details, main, EXIF);
    assert_eq!(exif.text(36867), Some("2024:05:06 07:08:09"));
    assert_eq!(led_to(&details, main, GPS).numbers(2), Some(vec![52, 1, 30, 1, 0, 1]));
}

#[test]
fn a_cr3_cut_short_gives_nothing() {
    let whole = empty();
    let cut = whole.windows(4).position(|kind| kind == b"CMT1").expect("the main part");
    assert!([12, cut, cut + 6].iter().all(|&end| details(&whole[..end]).is_none()));
}

#[test]
fn a_tiff_under_a_makers_mark_is_given_under_tiffs_own() {
    let mut file = Tiff::new(false);
    let first = file.directory(&[(272, Value::Text("E-M5 Mark III".into()))], 0);
    let plain = file.finished(first);
    for mark in [b"IIRO", b"IIRS", b"IIU\0"] {
        let bytes = [&mark[..], &plain[4..]].concat();
        assert_eq!(details(&bytes).as_ref(), Some(&plain));
    }
    assert_eq!(details(b"MMOR\0\0\0\x08").as_deref(), Some(&b"MM\0*\0\0\0\x08"[..]));
    assert_eq!(details(&plain), None, "an Exif reader takes it as it is");
    assert_eq!(details(b"no photo"), None);
}
