//! The hash of a picture without what is said of it, which tells copies of
//! one photo with other details from photos that only look alike.

use sin_core::ContentHash;

use crate::jpeg::{header, segments};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The chunks of a PNG that change what is seen, beside those every reader
/// must know, which start with a capital letter.
const SEEN: [&[u8]; 9] =
    [b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"tRNS", b"acTL", b"fcTL", b"fdAT"];

/// The hash of a JPEG's or PNG's picture as it is kept: the same for two
/// files whose pictures were never decoded apart, whatever their dates,
/// tags or captions are.
///
/// What a file keeps with its picture counts too: the video of a motion
/// photo, what brightens it on a better screen, or the frames it moves
/// through. Nothing for other kinds of file.
#[must_use]
pub fn picture_hash(bytes: &[u8]) -> Option<ContentHash> {
    let mut hasher = blake3::Hasher::new();
    let feed = if bytes.starts_with(PNG) { png } else { jpeg };
    feed(bytes, &mut hasher)?;
    Some(ContentHash::from_bytes(*hasher.finalize().as_bytes()))
}

fn jpeg(bytes: &[u8], hasher: &mut blake3::Hasher) -> Option<()> {
    let header = header(bytes)?;
    for (marker, held) in segments(header).filter(|(marker, held)| is_seen(*marker, held)) {
        hasher.update(&[marker]).update(held);
    }
    hasher.update(unpadded(bytes.get(header.len()..)?)?);
    Some(())
}

/// What is left of a JPEG after its header, but for blanks at its end.
fn unpadded(rest: &[u8]) -> Option<&[u8]> {
    rest.get(..=rest.iter().rposition(|byte| *byte != 0)?)
}

/// Whether a segment changes what is seen: not comments, nor what programs
/// add but for the colour profile and Adobe's kind of colours.
fn is_seen(marker: u8, held: &[u8]) -> bool {
    match marker {
        0xE2 => held.starts_with(b"ICC_PROFILE\0"),
        0xEE => held.starts_with(b"Adobe"),
        0xE0..=0xEF | 0xFE => false,
        _ => true,
    }
}

fn png(bytes: &[u8], hasher: &mut blake3::Hasher) -> Option<()> {
    let mut rest = bytes.get(PNG.len()..)?;
    while !rest.is_empty() {
        let (chunk, after) = chunk(rest)?;
        hasher.update(if is_drawn(chunk)? { chunk } else { &[] });
        rest = after;
    }
    Some(())
}

fn is_drawn(chunk: &[u8]) -> Option<bool> {
    Some(chunk.first()?.is_ascii_uppercase() || SEEN.contains(&chunk.get(..4)?))
}

/// The name and contents of a PNG's next chunk, and what comes after it and
/// its check sum.
fn chunk(rest: &[u8]) -> Option<(&[u8], &[u8])> {
    let (size, rest) = rest.split_first_chunk::<4>()?;
    let size = usize::try_from(u32::from_be_bytes(*size)).ok()?.checked_add(4)?;
    Some((rest.get(..size)?, rest.get(size.checked_add(4)?..)?))
}

#[cfg(test)]
mod tests {
    use exif::Tag;
    use image::{DynamicImage, ImageFormat, RgbImage};

    use super::*;
    use crate::fixture;

    fn saved(side: u32, format: ImageFormat) -> Vec<u8> {
        let picture =
            DynamicImage::ImageRgb8(RgbImage::from_pixel(side, 9, image::Rgb([9, 90, 9])));
        let mut file = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut file, format).expect("written");
        file.into_inner()
    }

    #[test]
    fn a_jpeg_said_other_things_of_is_the_same_picture() {
        let plain = saved(20, ImageFormat::Jpeg);
        let hash = picture_hash(&plain).expect("a picture");
        let told = fixture::with_exif(&plain, &[fixture::text(Tag::Model, "TestCam")]);
        assert_ne!(told, plain);
        assert_eq!(picture_hash(&told), Some(hash));
        assert_eq!(picture_hash(&[&told[..], &[0; 9]].concat()), Some(hash), "only padded");
        let moving = [&told[..], b"a motion photo's video"].concat();
        assert_ne!(picture_hash(&moving), Some(hash), "it holds more than the picture");
        assert_ne!(picture_hash(&saved(21, ImageFormat::Jpeg)), Some(hash));
        let profile = [&[0xFF, 0xD8, 0xFF, 0xE2, 0x00, 0x0E][..], b"ICC_PROFILE\0"].concat();
        assert_ne!(
            picture_hash(&[&profile[..], &plain[2..]].concat()),
            Some(hash),
            "other colours"
        );
        assert_eq!(picture_hash(&plain[..2]), None);
    }

    #[test]
    fn a_png_said_other_things_of_is_the_same_picture() {
        let plain = saved(20, ImageFormat::Png);
        let hash = picture_hash(&plain).expect("a picture");
        let with = |name: &[u8]| {
            let (start, rest) = plain.split_at(33);
            [start, &[0, 0, 0, 2], name, b"hi", &[0; 4], rest].concat()
        };
        assert_eq!(picture_hash(&with(b"tEXt")), Some(hash));
        for seen in [b"gAMA", b"fdAT"] {
            assert_ne!(picture_hash(&with(seen)), Some(hash));
        }
        assert_eq!(picture_hash(&plain[..40]), None, "cut short");
        assert_eq!(picture_hash(b"GIF89a"), None);
    }
}
