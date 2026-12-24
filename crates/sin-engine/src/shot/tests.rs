use exif::{Field, Value};

use super::*;
use crate::fixture::{text, with_exif};

fn whole(tag: Tag, value: u16) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value: Value::Short(vec![value]) }
}

fn ratio(tag: Tag, num: u32, denom: u32) -> Field {
    let value = Value::Rational(vec![exif::Rational { num, denom }]);
    Field { tag, ifd_num: In::PRIMARY, value }
}

/// A photo as small as one can be, with these fields.
pub(crate) fn photo(fields: &[Field]) -> Vec<u8> {
    with_exif(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9], fields)
}

/// The fields of a photo taken upright at 1/250 of a second.
pub(crate) fn settings() -> [Field; 6] {
    [
        text(Tag::LensModel, "Sigma 35mm "),
        whole(Tag::PhotographicSensitivity, 800),
        ratio(Tag::FNumber, 28, 10),
        ratio(Tag::ExposureTime, 1, 250),
        ratio(Tag::FocalLength, 35, 1),
        whole(Tag::Orientation, 6),
    ]
}

fn read(bytes: &[u8]) -> Option<Shot> {
    let start = crate::probe::start_of(&mut &*bytes).expect("read");
    shot(crate::probe::exif_in(&start).as_ref()?).map(|shot| *shot)
}

#[test]
fn what_the_camera_was_set_to_is_read() {
    let expected = Shot {
        lens: Some("Sigma 35mm".into()),
        iso: Some(800),
        aperture: Some(2.8),
        exposure: Some(1.0 / 250.0),
        focal: Some(35.0),
        turned: true,
    };
    assert_eq!(read(&photo(&settings())), Some(expected));
}

#[test]
fn a_photo_that_says_nothing_of_it_gives_none() {
    let blanks = [
        text(Tag::LensModel, "----"),
        whole(Tag::PhotographicSensitivity, 0),
        ratio(Tag::FNumber, 0, 0),
        ratio(Tag::ExposureTime, 0, 1),
        whole(Tag::Orientation, 3),
    ];
    assert_eq!(read(&photo(&blanks)), None);
    assert_eq!(read(b"no photo at all"), None);
    assert_eq!(read(b""), None);
}
