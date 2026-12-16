use std::io::Cursor;

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use image::ImageReader;
use sin_core::{CopyJob, Place, UtcSecond};

use crate::probe::{has_any_exif, has_readable_exif};

const SOI: [u8; 2] = [0xFF, 0xD8];
const EXIF_HEADER: &[u8] = b"Exif\0\0";
const APP0: u8 = 0xE0;
const APP1: u8 = 0xE1;
const START_OF_SCAN: u8 = 0xDA;
const END_OF_IMAGE: u8 = 0xD9;

pub(crate) fn patched(bytes: &[u8], job: &CopyJob) -> Option<Vec<u8>> {
    let wanted = job.taken.is_some() || job.place.is_some() || job.caption.is_some();
    if !(wanted && bytes.starts_with(&SOI) && !has_any_exif(bytes)) {
        return None;
    }
    let segment = app1_segment(&fields_of(job))?;
    let spliced = splice(bytes, &segment)?;
    faithful(bytes, &spliced).then_some(spliced)
}

fn faithful(before: &[u8], after: &[u8]) -> bool {
    has_any_exif(after) && pixels(before).is_some_and(|kept| pixels(after) == Some(kept))
}

fn fields_of(job: &CopyJob) -> Vec<Field> {
    let text = |tag, value: &str| field(tag, Value::Ascii(vec![value.as_bytes().to_vec()]));
    let stamp = job.taken.and_then(UtcSecond::exif_text).map(|stamp| {
        [text(Tag::DateTimeOriginal, &stamp), text(Tag::OffsetTimeOriginal, "+00:00")]
    });
    let caption = job.caption.as_deref().map(|caption| text(Tag::ImageDescription, caption));
    stamp
        .into_iter()
        .flatten()
        .chain(job.place.into_iter().flat_map(place_fields))
        .chain(caption)
        .collect()
}

const fn field(tag: Tag, value: Value) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value }
}

/// The EXIF GPS fields that say where `place` is: latitude, longitude
/// and, when known, altitude.
#[must_use]
pub fn place_fields(place: Place) -> Vec<Field> {
    let (latitude, longitude) = (place.latitude(), place.longitude());
    let reference = |tag, text: &str| field(tag, Value::Ascii(vec![text.as_bytes().to_vec()]));
    let base = vec![
        reference(Tag::GPSLatitudeRef, if latitude < 0.0 { "S" } else { "N" }),
        field(Tag::GPSLatitude, degrees(latitude.abs())),
        reference(Tag::GPSLongitudeRef, if longitude < 0.0 { "W" } else { "E" }),
        field(Tag::GPSLongitude, degrees(longitude.abs())),
    ];
    let altitude = place.altitude().into_iter().flat_map(|metres| {
        [
            field(Tag::GPSAltitudeRef, Value::Byte(vec![u8::from(metres < 0.0)])),
            field(Tag::GPSAltitude, Value::Rational(vec![ratio(metres.abs() * 100.0, 100)])),
        ]
    });
    base.into_iter().chain(altitude).collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded coordinate maths"
)]
fn degrees(absolute: f64) -> Value {
    let whole = absolute.floor();
    let minutes_total = (absolute - whole) * 60.0;
    let minutes = minutes_total.floor();
    let seconds = (minutes_total - minutes) * 60.0;
    Value::Rational(vec![
        Rational { num: whole as u32, denom: 1 },
        Rational { num: minutes as u32, denom: 1 },
        ratio(seconds * 10_000.0, 10_000),
    ])
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded coordinate maths"
)]
const fn ratio(scaled: f64, denom: u32) -> Rational {
    Rational { num: scaled.round() as u32, denom }
}

fn app1_segment(fields: &[Field]) -> Option<Vec<u8>> {
    let mut writer = Writer::new();
    for field in fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).ok()?;
    let payload = [EXIF_HEADER, &tiff.into_inner()].concat();
    let length = u16::try_from(payload.len() + 2).ok()?;
    Some([&[0xFF, APP1][..], &length.to_be_bytes(), &payload].concat())
}

struct Header<'a> {
    kept: Vec<&'a [u8]>,
    dropped: usize,
    rest: &'a [u8],
}

fn segment_at(bytes: &[u8], at: usize) -> Option<(u8, &[u8])> {
    let (&prefix, &marker) = (bytes.get(at)?, bytes.get(at + 1)?);
    if prefix != 0xFF {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]));
    let end = at.checked_add(2)?.checked_add(length)?;
    Some((marker, bytes.get(at..end).filter(|_| length >= 2)?))
}

fn header_segments(bytes: &[u8]) -> Option<Header<'_>> {
    let mut at = SOI.len();
    let mut kept = Vec::new();
    let mut dropped = 0;
    loop {
        let marker = *bytes.get(at + 1)?;
        if bytes.get(at)? == &0xFF && (marker == START_OF_SCAN || marker == END_OF_IMAGE) {
            return Some(Header { kept, dropped, rest: &bytes[at..] });
        }
        let (marker, segment) = segment_at(bytes, at)?;
        if marker == APP1 && segment[4..].starts_with(EXIF_HEADER) {
            dropped += 1;
        } else {
            kept.push(segment);
        }
        at += segment.len();
    }
}

fn splice(bytes: &[u8], segment: &[u8]) -> Option<Vec<u8>> {
    let header = header_segments(bytes)?;
    if header.dropped > 0 && !has_readable_exif(bytes) {
        return None;
    }
    let after_jfif = usize::from(header.kept.first().is_some_and(|s| s[1] == APP0));
    let (before, after) = header.kept.split_at(after_jfif);
    Some([&SOI[..], &before.concat(), segment, &after.concat(), header.rest].concat())
}

fn pixels(bytes: &[u8]) -> Option<Vec<u8>> {
    let decoded = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    Some(decoded.into_bytes())
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb, RgbImage};
    use sin_core::{ContentHash, Place};

    use super::*;

    fn jpeg(shade: u8) -> Vec<u8> {
        let image = RgbImage::from_fn(64, 48, |x, y| {
            Rgb([shade, u8::try_from(x * 3).unwrap_or(0), u8::try_from(y * 4).unwrap_or(0)])
        });
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Jpeg).expect("encode");
        bytes.into_inner()
    }

    fn hollow(jpeg: &[u8]) -> Vec<u8> {
        let payload = b"Exif\0\0MM\0*\0\0\0\x08\0\0\0\0\0\0";
        let length = u16::try_from(payload.len() + 2).expect("small");
        [&jpeg[..2], &[0xFF, APP1], &length.to_be_bytes(), payload.as_slice(), &jpeg[2..]].concat()
    }

    fn job(taken: Option<UtcSecond>, place: Option<Place>, caption: Option<&str>) -> CopyJob {
        CopyJob {
            from: "a.jpg".into(),
            to: "a.jpg".into(),
            stamp: None,
            taken,
            content: ContentHash::from_bytes([0; 32]),
            bytes: 0,
            place,
            caption: caption.map(str::to_owned),
        }
    }

    const fn moment() -> UtcSecond {
        UtcSecond::from_unix(1_710_000_000)
    }

    fn here() -> Option<Place> {
        Place::try_new(48.8584, -2.2945, None)
    }

    fn occurrences(bytes: &[u8]) -> usize {
        bytes.windows(EXIF_HEADER.len()).filter(|window| *window == EXIF_HEADER).count()
    }

    #[test]
    fn any_one_wanted_field_is_enough() {
        let plain = jpeg(40);
        for wanted in
            [job(Some(moment()), None, None), job(None, here(), None), job(None, None, Some("hi"))]
        {
            let patched = patched(&plain, &wanted).expect("patched");
            assert!(has_any_exif(&patched));
        }
    }

    #[test]
    fn nothing_wanted_means_nothing_patched() {
        assert!(patched(&jpeg(40), &job(None, None, None)).is_none());
    }

    #[test]
    fn only_jpeg_bytes_are_patched() {
        assert!(patched(b"\x89PNG not a jpeg", &job(Some(moment()), None, None)).is_none());
    }

    #[test]
    fn existing_exif_is_never_replaced() {
        let tagged = patched(&jpeg(40), &job(Some(moment()), None, None)).expect("patched");
        assert!(patched(&tagged, &job(None, here(), Some("other"))).is_none());
    }

    #[test]
    fn the_new_block_follows_the_jfif_header_and_replaces_an_empty_one() {
        let source = hollow(&jpeg(40));
        assert_eq!(occurrences(&source), 1);
        let patched = patched(&source, &job(Some(moment()), None, None)).expect("patched");
        assert_eq!(&patched[..4], &[0xFF, 0xD8, 0xFF, APP0]);
        let length = usize::from(u16::from_be_bytes([patched[4], patched[5]]));
        assert_eq!(&patched[4 + length..4 + length + 2], &[0xFF, APP1]);
        assert_eq!(occurrences(&patched), 1);
    }

    #[test]
    fn an_unreadable_exif_block_blocks_patching() {
        let plain = jpeg(40);
        let payload = b"Exif\0\0garbage";
        let length = u16::try_from(payload.len() + 2).expect("small");
        let damaged =
            [&plain[..2], &[0xFF, APP1], &length.to_be_bytes(), payload.as_slice(), &plain[2..]]
                .concat();
        assert!(patched(&damaged, &job(Some(moment()), None, None)).is_none());
    }

    #[test]
    fn truncated_headers_are_refused_not_panicked_on() {
        let plain = jpeg(40);
        for cut in [0, 1, 2, 3, 4, 10, 20] {
            drop(patched(&plain[..cut.min(plain.len())], &job(Some(moment()), None, None)));
        }
    }

    #[test]
    fn other_application_segments_survive_the_patch() {
        let plain = jpeg(40);
        let payload = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>";
        let length = u16::try_from(payload.len() + 2).expect("small");
        let with_xmp =
            [&plain[..2], &[0xFF, APP1], &length.to_be_bytes(), payload.as_slice(), &plain[2..]]
                .concat();
        let patched = patched(&with_xmp, &job(Some(moment()), None, None)).expect("patched");
        assert!(patched.windows(payload.len()).any(|window| window == payload.as_slice()));
        assert!(has_any_exif(&patched));
    }

    #[test]
    fn a_patch_is_faithful_only_with_the_same_pixels_and_readable_exif() {
        let plain = jpeg(40);
        let tagged = patched(&plain, &job(Some(moment()), None, None)).expect("patched");
        let other = patched(&jpeg(200), &job(Some(moment()), None, None)).expect("patched");
        assert!(faithful(&plain, &tagged));
        assert!(!faithful(&plain, &plain));
        assert!(!faithful(&plain, &other));
        assert!(!faithful(b"junk", &tagged));
    }

    #[test]
    fn pixels_tell_pictures_apart() {
        assert_eq!(pixels(&jpeg(40)), pixels(&jpeg(40)));
        assert_ne!(pixels(&jpeg(40)), pixels(&jpeg(200)));
        assert!(pixels(b"nonsense").is_none());
        assert!(pixels(&jpeg(40)).is_some_and(|bytes| !bytes.is_empty()));
    }
}
