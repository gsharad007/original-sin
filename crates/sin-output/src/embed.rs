//! Putting an XMP packet into a copy, so that it carries its creator,
//! copyright, caption, tags and date wherever it goes.
//!
//! JPEG keeps the packet in an `APP1` segment and PNG in an `iTXt` chunk,
//! where Windows, Lightroom, digiKam and the web read it. WebP, TIFF and
//! AVIF copies take it as details are written into such photos.

const JPEG_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_XMP: &[u8] = b"XML:com.adobe.xmp";
/// The PNG signature and the header chunk that must come first.
const PNG_HEAD: usize = 8 + 4 + 4 + 13 + 4;

/// The picture with the packet in it, or as it was if there is no packet,
/// it is of a kind that holds none, or the packet does not fit.
#[must_use]
pub fn embed(bytes: Vec<u8>, packet: Option<&str>) -> Vec<u8> {
    let Some(packet) = packet else { return bytes };
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes, packet)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        png(bytes, packet)
    } else {
        crate::writeback::put(&bytes, packet).unwrap_or(bytes)
    }
}

/// After the start and any JFIF segment, which must come first.
fn jpeg(bytes: Vec<u8>, packet: &str) -> Vec<u8> {
    let Ok(length) = u16::try_from(2 + JPEG_XMP.len() + packet.len()) else { return bytes };
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(JPEG_XMP);
    segment.extend_from_slice(packet.as_bytes());
    let at = after_jfif(&bytes);
    spliced(bytes, at, &segment)
}

/// Straight after the header chunk.
fn png(bytes: Vec<u8>, packet: &str) -> Vec<u8> {
    if bytes.get(12..16) != Some(b"IHDR") {
        return bytes;
    }
    let mut data = PNG_XMP.to_vec();
    // WHY: the keyword's end, no compression, no language, no translated keyword, each ended
    data.extend_from_slice(&[0, 0, 0, 0, 0]);
    data.extend_from_slice(packet.as_bytes());
    let Some(chunk) = png_chunk(*b"iTXt", &data) else { return bytes };
    spliced(bytes, PNG_HEAD, &chunk)
}

/// Where a JPEG's first segment of its own may go: after its start and
/// any JFIF segment, which must come first.
pub(crate) fn after_jfif(bytes: &[u8]) -> usize {
    match bytes.get(2..6) {
        Some(&[0xFF, 0xE0, high, low]) => 4 + usize::from(u16::from_be_bytes([high, low])),
        _ => 2,
    }
}

/// A PNG chunk of this kind holding `data`, with its length and check;
/// none if the data is too long for one.
pub(crate) fn png_chunk(kind: [u8; 4], data: &[u8]) -> Option<Vec<u8>> {
    let length = u32::try_from(data.len()).ok()?;
    let mut chunk = length.to_be_bytes().to_vec();
    chunk.extend_from_slice(&kind);
    chunk.extend_from_slice(data);
    let crc = crc32(chunk.get(4..).unwrap_or_default());
    chunk.extend_from_slice(&crc.to_be_bytes());
    Some(chunk)
}

fn spliced(bytes: Vec<u8>, at: usize, inserted: &[u8]) -> Vec<u8> {
    let Some((head, tail)) = bytes.split_at_checked(at) else { return bytes };
    let mut out = Vec::with_capacity(bytes.len() + inserted.len());
    out.extend_from_slice(head);
    out.extend_from_slice(inserted);
    out.extend_from_slice(tail);
    out
}

/// The CRC that ends every PNG chunk (ISO 3309), worked out bit by bit:
/// a packet is a few kilobytes.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 }
        })
    })
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, RgbImage};
    use sin_catalog::xmp;

    use super::*;
    use crate::export::{Format, encode};

    const PACKET: &str = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">\u{a9} Ann</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>";

    fn picture(format: Format) -> Vec<u8> {
        encode(&DynamicImage::ImageRgb8(RgbImage::new(8, 6)), format).expect("encoded")
    }

    #[test]
    fn copies_carry_the_packet_and_still_open() {
        let formats = [Format::Jpeg { quality: 90 }, Format::Png, Format::WebP, Format::Tiff];
        for format in formats {
            let with = embed(picture(format), Some(PACKET));
            let found = xmp::embedded(&with).map(xmp::read).expect("a packet");
            assert_eq!(found.copyright.as_deref(), Some("\u{a9} Ann"), "{format:?}");
            let back = image::load_from_memory(&with).expect("still a picture");
            assert_eq!((back.width(), back.height()), (8, 6));
        }
    }

    #[test]
    fn the_jfif_segment_stays_first_and_other_formats_are_left_alone() {
        let jpeg = picture(Format::Jpeg { quality: 90 });
        let with = embed(jpeg.clone(), Some(PACKET));
        if jpeg.get(2..4) == Some(&[0xFF, 0xE0]) {
            assert_eq!(with.get(2..4), Some(&[0xFF, 0xE0][..]));
        }
        assert_eq!(embed(jpeg.clone(), None), jpeg);
        let gif = b"GIF89a".to_vec();
        assert_eq!(embed(gif.clone(), Some(PACKET)), gif);
        let huge = "x".repeat(70_000);
        assert_eq!(embed(jpeg.clone(), Some(&huge)), jpeg, "too big for one segment");
        assert_eq!(embed(b"\x89PNG\r\n\x1a\nxxxxjunk".to_vec(), Some(PACKET)).len(), 16);
        assert_eq!(embed(vec![0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xFF], Some(PACKET)).len(), 6);
    }

    #[test]
    fn the_chunk_check_matches_the_standard() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
