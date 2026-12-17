use super::*;
use crate::scene::developed;

#[test]
fn black_levels_given_for_four_places_are_one_for_each_colour() {
    assert_eq!(by_colour(&[10, 20, 30, 40]), Some([10.0, 25.0, 40.0]));
    assert_eq!(by_colour(&[10, 20, 30]), None);
}

#[test]
fn readings_two_bytes_each_need_every_byte() {
    assert_eq!(words(Order::Little, &[1, 0, 2, 1], 2), Some(vec![1, 258]));
    assert_eq!(words(Order::Big, &[1, 0, 2, 1], 2), Some(vec![256, 513]));
    assert_eq!(words(Order::Little, &[1, 0, 2], 2), None);
}

#[test]
fn files_of_other_makes_are_not_read_here() {
    use crate::fixture::{CameraFile, Value};
    let file = CameraFile {
        main: vec![(271, Value::Text("SOMEONE ELSE".into()))],
        ..CameraFile::default()
    };
    let bytes = file.bytes();
    assert_eq!(read(&bytes, &crate::tiff::directories(&bytes).expect("a TIFF")), None);
    assert!(developed(&bytes).is_none());
}

/// What `read` finds in a made-up file.
pub(super) fn read_with(
    file: &crate::fixture::CameraFile,
    read: impl Fn(&[u8], &[Ifd<'_>]) -> Option<Camera>,
) -> Option<Camera> {
    let bytes = file.bytes();
    read(&bytes, &crate::tiff::directories(&bytes)?)
}
