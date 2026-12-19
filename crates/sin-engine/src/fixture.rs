//! Photos made up for tests, here and in the crates built on this one.

use exif::{Field, In, Tag, Value};

/// A text field of the photo's details.
#[must_use]
pub fn text(tag: Tag, text: &str) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value: Value::Ascii(vec![text.as_bytes().to_vec()]) }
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
    crate::restore::exif_payload(fields)
        .map_or_else(|| jpeg.to_vec(), |payload| with_app1(jpeg, &payload))
}

/// The JPEG with a details segment that holds nothing.
#[must_use]
pub fn with_empty_exif(jpeg: &[u8]) -> Vec<u8> {
    with_app1(jpeg, b"Exif\0\0MM\0*\0\0\0\x08\0\0\0\0\0\0")
}
