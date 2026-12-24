use crate::camera::cr3::tests::empty;
use crate::fixture::{CameraFile, Dng, RGGB, Value};
use crate::scene::{LONG, WIDE};
use crate::size;
use sin_cast::SaturatingFrom;

fn long(value: u32) -> Value {
    Value::Longs(vec![value])
}

#[test]
fn a_cr3_says_how_big_its_picture_is() {
    let expected = (u32::saturating_from(WIDE), u32::saturating_from(LONG));
    assert_eq!(size(&empty()), Some(expected));
}

#[test]
fn the_picture_is_the_largest_in_the_file_not_the_small_copy_before_it() {
    let nikon = CameraFile {
        main: vec![(256, long(160)), (257, long(120)), (271, Value::Text("NIKON".into()))],
        raw: vec![(256, long(6000)), (257, long(4000))],
        ..CameraFile::default()
    };
    assert_eq!(size(&nikon.bytes()), Some((6000, 4000)));
}

#[test]
fn a_dngs_picture_is_as_big_as_what_it_is_cropped_to() {
    let dng = Dng::bayer(8, 6, RGGB, &[0; 48]);
    assert_eq!(size(&dng.bytes()), Some((8, 6)));
    let cropped = dng.with(50720, Value::Longs(vec![6, 4]), false);
    assert_eq!(size(&cropped.bytes()), Some((6, 4)));
}

#[test]
fn a_file_that_says_nothing_of_it_has_no_size() {
    assert_eq!(size(b"no photo"), None);
    assert_eq!(size(b"II*\0\0\0\0\0"), None);
}
