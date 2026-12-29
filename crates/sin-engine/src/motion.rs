//! The clip a motion photo holds after its picture, and pictures that end
//! too soon.

use memchr::memmem;
use sin_core::ContentHash;

use crate::jpeg::header;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The largest first box of a clip: what kind of file it is, in brief.
const LARGEST_START: u32 = 256;
/// What a motion photo's header says of its clip: the older words, and the newer.
const WORDS: [&[u8]; 2] = [b"MicroVideo", b"MotionPhoto"];

/// The hash of the clip a JPEG holds after its picture, up to its end.
pub(crate) fn clip(bytes: &[u8]) -> Option<ContentHash> {
    let after = bytes.get(header(bytes)?.len()..)?;
    let starts = memmem::find_iter(after, b"ftyp").filter_map(|at| at.checked_sub(4));
    let clip = starts.filter_map(|at| after.get(at..)).find(|clip| is_video(clip))?;
    Some(ContentHash::from_bytes(*blake3::hash(clip).as_bytes()))
}

/// Whether this starts as a video does: with a small box, not by chance.
fn is_video(clip: &[u8]) -> bool {
    let size = clip.first_chunk::<4>().map_or(0, |size| u32::from_be_bytes(*size));
    let brand = clip.get(8..12).unwrap_or_default();
    (16..=LARGEST_START).contains(&size) && brand.iter().all(|b| b.is_ascii_graphic() || *b == b' ')
}

/// Whether a photo's start says that a clip comes after the picture.
pub(crate) fn promises_clip(start: &[u8]) -> bool {
    let header = header(start).unwrap_or_default();
    WORDS.iter().any(|word| memmem::find(header, word).is_some())
}

/// Whether a JPEG or PNG ends before its picture does.
pub(crate) fn is_cut_short(bytes: &[u8]) -> bool {
    let (from, end) = if bytes.starts_with(PNG) {
        (PNG.len(), &b"IEND"[..])
    } else if let Some(header) = header(bytes) {
        (header.len(), &[0xFF, 0xD9][..])
    } else {
        return false;
    };
    bytes.get(from..).is_some_and(|picture| memmem::find(picture, end).is_none())
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, ImageFormat, RgbImage};

    use super::*;

    const CLIP: &[u8] = b"\0\0\0\x14ftypisom\0\0\x02\0isommoov";

    fn saved(format: ImageFormat) -> Vec<u8> {
        let mut file = std::io::Cursor::new(Vec::new());
        let picture = DynamicImage::ImageRgb8(RgbImage::new(16, 9));
        picture.write_to(&mut file, format).expect("written");
        file.into_inner()
    }

    #[test]
    fn the_clip_is_found_behind_the_picture_whatever_else_is_there() {
        let picture = saved(ImageFormat::Jpeg);
        assert_eq!(clip(&picture), None);
        let moving = [&picture[..], b"more ftyp of nothing", CLIP].concat();
        assert_eq!(clip(&moving), Some(ContentHash::from_bytes(*blake3::hash(CLIP).as_bytes())));
        assert_eq!(clip(CLIP), None, "a video holds none");
    }

    #[test]
    fn words_that_only_look_like_a_clip_are_none() {
        let picture = saved(ImageFormat::Jpeg);
        let after = |tail: &[u8]| clip(&[&picture[..], tail].concat());
        assert_eq!(after(b"\0\0\x02\0ftypisom\0\0\0\0"), None, "too large a start");
        assert_eq!(after(b"\0\0\0\x0fftypisom\0\0\0\0"), None, "too small");
        assert_eq!(after(b"\0\0\0\x14ftyp\x01som\0\0\0\0"), None, "no brand");
    }

    #[test]
    fn a_picture_without_its_end_was_cut_short() {
        let picture = saved(ImageFormat::Jpeg);
        assert!(!is_cut_short(&picture));
        assert!(!is_cut_short(&[&picture[..], CLIP].concat()));
        assert!(is_cut_short(&picture[..picture.len() - 2]));
        let png = saved(ImageFormat::Png);
        assert!(!is_cut_short(&png));
        assert!(is_cut_short(&png[..png.len() - 9]));
        assert!(!is_cut_short(b"GIF89a"), "nothing is said of other kinds");
    }
}
