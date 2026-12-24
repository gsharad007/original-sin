use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};
use sin_core::VisualHash;
use std::io::Cursor;
use std::path::Path;

/// Opens the picture in a file's bytes, turned upright; the path says what
/// kind of file it is.
pub type Decode = fn(&[u8], &Path) -> Option<DynamicImage>;

const COLUMNS: u32 = 9;
const ROWS: u32 = 8;
/// The most memory a decoded picture may take: a gigabyte, room for a
/// 300-megapixel photo. A file that claims more is refused before any is
/// set aside, so a few broken bytes cannot ask for gigabytes.
pub const MOST_DECODED_BYTES: u64 = 1 << 30;

/// The picture a decoder holds, unless it would take more memory than a
/// photo can; some decoders do not check their size against the limits.
pub fn decoded(decoder: impl ImageDecoder) -> Option<DynamicImage> {
    if decoder.total_bytes() > MOST_DECODED_BYTES {
        return None;
    }
    DynamicImage::from_decoder(decoder).ok()
}

/// The picture in a file of an everyday kind, turned upright.
pub(crate) fn plain(bytes: &[u8], _: &Path) -> Option<DynamicImage> {
    let mut stream =
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = stream.orientation().ok();
    let mut decoded = decoded(stream)?;
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    Some(decoded)
}

/// The 64-bit difference hash of an already decoded and oriented picture.
#[must_use]
pub fn visual_hash_of(decoded: &DynamicImage) -> VisualHash {
    let grey = decoded.resize_exact(COLUMNS, ROWS, FilterType::Triangle).to_luma8();
    let bits =
        (0..ROWS).flat_map(|y| (0..COLUMNS - 1).map(move |x| (x, y))).fold(0u64, |acc, (x, y)| {
            let brighter = grey.get_pixel(x, y).0[0] > grey.get_pixel(x + 1, y).0[0];
            acc * 2 + u64::from(brighter)
        });
    VisualHash::from_bits(bits)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{ImageFormat, Rgb, RgbImage};

    use super::*;

    fn visual_hash(bytes: &[u8]) -> Option<VisualHash> {
        plain(bytes, Path::new("a.png")).as_ref().map(visual_hash_of)
    }

    fn png_of(shade: impl Fn(u32) -> u8) -> Vec<u8> {
        let image = RgbImage::from_fn(90, 80, |x, _| Rgb([shade(x); 3]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).expect("encode");
        bytes.into_inner()
    }

    #[test]
    fn a_flat_picture_has_no_bright_edges() {
        assert_eq!(visual_hash(&png_of(|_| 100)).map(VisualHash::bits), Some(0));
    }

    #[test]
    fn brightening_to_the_right_has_no_bright_edges() {
        let rising = png_of(|x| u8::try_from(x * 2).unwrap_or(255));
        assert_eq!(visual_hash(&rising).map(VisualHash::bits), Some(0));
    }

    #[test]
    fn darkening_to_the_right_sets_every_bit() {
        let falling = png_of(|x| 250 - u8::try_from(x * 2).unwrap_or(0));
        assert_eq!(visual_hash(&falling).map(VisualHash::bits), Some(u64::MAX));
    }

    #[test]
    fn a_single_bright_column_sets_the_bits_around_it() {
        let spike = png_of(|x| if (20..30).contains(&x) { 250 } else { 10 });
        let bits = visual_hash(&spike).map(VisualHash::bits).expect("hash");
        assert_ne!(bits, 0);
        assert_ne!(bits, u64::MAX);
    }

    #[test]
    fn rubbish_has_no_hash() {
        assert_eq!(visual_hash(b"not a picture"), None);
    }

    #[test]
    fn a_picture_claiming_to_be_huge_is_refused_unread() {
        let mut huge = b"GIF89a".to_vec();
        huge.extend([0x60, 0xEA, 0x60, 0xEA, 0x00, 0x00, 0x00]);
        huge.extend(b",\0\0\0\0\x60\xEA\x60\xEA\0\x02\x02\x44\x01\0;");
        assert_eq!(visual_hash(&huge), None);
        assert!(visual_hash(&png_of(|_| 100)).is_some(), "a real one still is");
    }
}
