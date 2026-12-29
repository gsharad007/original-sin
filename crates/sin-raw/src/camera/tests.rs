use super::*;
use crate::fixture::{Tiff, Value, sensor_tags};
use crate::scene::developed;
use sin_cast::SaturatingFrom;

/// A file whose one directory says how the sensor's readings are kept, in
/// however many strips, its Exif holding the filter and a maker note.
pub(super) struct Single {
    pub make: &'static str,
    /// The sensor's size, a reading's bits, and how the readings are kept.
    pub size: (usize, usize),
    pub kept: (u16, u16),
    pub strips: Vec<Vec<u8>>,
    pub note: Vec<u8>,
}

impl Single {
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut file = Tiff::new(false);
        let starts = self.strips.iter().map(|strip| file.blob(strip)).collect();
        let lengths = self.strips.iter().map(|strip| u32::saturating_from(strip.len())).collect();
        let pattern = Value::Undefined(vec![2, 0, 2, 0, 0, 1, 1, 2]);
        let note = Value::Undefined(self.note.clone());
        let exif = file.directory(&[(37500, note), (41730, pattern)], 0);
        let size = (u32::saturating_from(self.size.0), u32::saturating_from(self.size.1));
        let mut main = sensor_tags(size, self.kept, [0, 1, 1, 2]);
        main.extend([
            (271, Value::Text(self.make.into())),
            (273, Value::Longs(starts)),
            (279, Value::Longs(lengths)),
            (34665, Value::Longs(vec![exif])),
        ]);
        let main = file.directory(&main, 0);
        file.finished(main)
    }

    pub(super) fn read(&self) -> Option<Camera> {
        let bytes = self.bytes();
        read(&bytes, &crate::tiff::directories(&bytes)?)
    }
}

/// Readings in two bytes each, the lower first.
pub(super) fn doubled(samples: &[u16]) -> Vec<u8> {
    samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// A maker note's directory that holds all its values itself.
pub(super) fn directory(entries: &[(u16, Value)]) -> Vec<u8> {
    Tiff::new(false).directory_bytes(entries, 0)
}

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
    use crate::fixture::CameraFile;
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
