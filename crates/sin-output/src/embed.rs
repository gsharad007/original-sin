//! Putting an XMP packet into a file this app makes.
//!
//! So the file carries its creator, copyright, caption, tags and date
//! wherever it goes, and how it was made: from which originals, with which
//! edits and settings.
//!
//! JPEG keeps the packet in an `APP1` segment, PNG in an `iTXt` chunk, WebP
//! in an `XMP ` chunk, TIFF in tag 700 and AVIF in an item of its `meta`
//! box, where Windows, Lightroom, digiKam and the web read it. Only a file
//! just made is written into; an original never is.

use md5::{Digest as _, Md5};
use sin_catalog::{Making, xmp};

mod avif;
mod tiff;
pub mod video;
mod webp;

const JPEG_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// How much of a long packet goes in each segment of a JPEG, as the XMP
/// specification says.
const PART: usize = 65_400;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_XMP: &[u8] = b"XML:com.adobe.xmp";
/// The PNG signature and the header chunk that must come first.
const PNG_HEAD: usize = 8 + 4 + 4 + 13 + 4;

/// The picture, saying what the packet `said` does, if there is one, and
/// how the picture was made.
///
/// # Errors
///
/// Fails when the picture is of a kind that cannot say so.
pub fn embed(bytes: &[u8], said: Option<&str>, making: &Making) -> Result<Vec<u8>, String> {
    let packet = xmp::telling(said, making);
    let made = if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes, said, &packet)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        png(bytes, &packet)
    } else if bytes.starts_with(b"RIFF") {
        webp::with(bytes, &packet)
    } else if bytes.starts_with(b"II*\0") {
        tiff::with(bytes, &packet)
    } else {
        avif::with(bytes, &packet)
    };
    made.ok_or_else(|| "The copy cannot say how it was made.".to_owned())
}

/// After the start and any JFIF segment, which must come first.
fn jpeg(bytes: &[u8], said: Option<&str>, packet: &str) -> Option<Vec<u8>> {
    let short = segment(&[JPEG_XMP, packet.as_bytes()].concat());
    let details = short.or_else(|| long(said, packet))?;
    spliced(bytes, after_jfif(bytes), &details)
}

/// The segments of a packet too long for one: the first says what `said`
/// does, if that fits, and that the rest follows, and the others hold the
/// whole in parts.
fn long(said: Option<&str>, packet: &str) -> Option<Vec<u8>> {
    let whole = xmp::embedded(packet.as_bytes())?.as_bytes();
    let hash = format!("{:032X}", u128::from_be_bytes(Md5::digest(whole).into()));
    let first = |said| segment(&[JPEG_XMP, xmp::continued(said, &hash).as_bytes()].concat());
    let start = [xmp::PART, hash.as_bytes(), &u32::try_from(whole.len()).ok()?.to_be_bytes()];
    let start = start.concat();
    let parts = whole
        .chunks(PART)
        .zip((0_u32..).step_by(PART))
        .map(|(part, offset)| segment(&[&start, &offset.to_be_bytes()[..], part].concat()));
    let parts = parts.collect::<Option<Vec<_>>>()?.concat();
    Some([first(said).or_else(|| first(None))?, parts].concat())
}

/// An `APP1` segment holding `body`, if it fits in one.
fn segment(body: &[u8]) -> Option<Vec<u8>> {
    let length = u16::try_from(2 + body.len()).ok()?;
    Some([&[0xFF, 0xE1][..], &length.to_be_bytes(), body].concat())
}

/// Straight after the header chunk.
fn png(bytes: &[u8], packet: &str) -> Option<Vec<u8>> {
    (bytes.get(12..16) == Some(b"IHDR")).then_some(())?;
    // WHY: the keyword's end, no compression, no language, no translated keyword, each ended
    let data = [PNG_XMP, &[0; 5], packet.as_bytes()].concat();
    spliced(bytes, PNG_HEAD, &png_chunk(*b"iTXt", &data)?)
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
fn png_chunk(kind: [u8; 4], data: &[u8]) -> Option<Vec<u8>> {
    let length = u32::try_from(data.len()).ok()?;
    let body = [&kind, data].concat();
    Some([&length.to_be_bytes()[..], &body, &crc32(&body).to_be_bytes()].concat())
}

fn spliced(bytes: &[u8], at: usize, inserted: &[u8]) -> Option<Vec<u8>> {
    let (head, tail) = bytes.split_at_checked(at)?;
    Some([head, inserted, tail].concat())
}

/// The CRC that ends every PNG chunk (ISO 3309), worked out bit by bit:
/// a packet is a few kilobytes.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 }
        })
    })
}

#[cfg(test)]
mod tests;
