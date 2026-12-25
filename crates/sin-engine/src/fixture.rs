//! Photos made up for tests, here and in the crates built on this one.

use std::io::Cursor;

use exif::experimental::Writer;
use exif::{Field, In, Tag, Value};
use sin_core::{ContentHash, CopyJob};

/// A text field of the photo's details.
#[must_use]
pub fn text(tag: Tag, text: &str) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value: Value::Ascii(vec![text.as_bytes().to_vec()]) }
}

/// The copy of a file that holds nothing special, to its own name.
#[must_use]
pub fn job(name: &str) -> CopyJob {
    CopyJob {
        from: name.into(),
        to: name.into(),
        stamp: None,
        taken: None,
        clock: None,
        content: ContentHash::from_bytes([1; 32]),
        bytes: 1,
        place: None,
        caption: None,
    }
}

/// The JPEG with an application segment holding `payload` straight after
/// its start; the JPEG as it was if the payload is too long for one.
#[must_use]
pub fn with_app1(jpeg: &[u8], payload: &[u8]) -> Vec<u8> {
    let Ok(length) = u16::try_from(payload.len() + 2) else { return jpeg.to_vec() };
    match jpeg.split_at_checked(2) {
        Some((start, rest)) => {
            [start, &[0xFF, 0xE1], &length.to_be_bytes(), payload, rest].concat()
        }
        None => jpeg.to_vec(),
    }
}

/// The JPEG with details holding `fields`; the JPEG as it was if the
/// fields cannot be written.
#[must_use]
pub fn with_exif(jpeg: &[u8], fields: &[Field]) -> Vec<u8> {
    let written = |tiff: Vec<u8>| with_app1(jpeg, &[&b"Exif\0\0"[..], &tiff].concat());
    tiff_of(fields, false).map_or_else(|| jpeg.to_vec(), written)
}

/// The fields as a TIFF directory, in either byte order.
pub(crate) fn tiff_of(fields: &[Field], little_endian: bool) -> Option<Vec<u8>> {
    let mut writer = Writer::new();
    for field in fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, little_endian).ok()?;
    Some(tiff.into_inner())
}

/// The JPEG with a details segment that holds nothing.
#[must_use]
pub fn with_empty_exif(jpeg: &[u8]) -> Vec<u8> {
    with_app1(jpeg, b"Exif\0\0MM\0*\0\0\0\x08\0\0\0\0\0\0")
}
