use std::io::{self, Cursor, Read};

use exif::{In, Tag, Value};
use sin_core::{
    Camera, ContentHash, Dimensions, Facts, Fraction, LocalSecond, MediaKind, Place, UtcSecond,
};

use crate::listing::Item;
use crate::motion;
use crate::video::{self, Sniffer};
use sin_cast::SaturatingFrom;

const MAX_PHOTO_BYTES: u64 = 268_435_456;
pub(crate) const CHUNK_BYTES: usize = 262_144;
/// The most memory set aside for a photo by what is only said of its size.
const LIKELY_MOST: u64 = 33_554_432;
/// How much of a photo is read for its details, which JPEG and TIFF keep at
/// the start.
const START_BYTES: u64 = 524_288;

/// A file's hash, its bytes when kept, and a video's `moov` box when found.
pub(crate) type Hashed = (ContentHash, Option<Vec<u8>>, Option<Vec<u8>>);

/// Hashes what `reader` gives, keeping the bytes, `size` of them as far as is
/// known, when asked, and catching a video's `moov` box on the way when asked.
pub(crate) fn hash_keep_and_sniff(
    reader: &mut dyn Read,
    (size, keep): (u64, bool),
    sniff: bool,
) -> io::Result<Hashed> {
    let mut hasher = blake3::Hasher::new();
    let mut kept = keep.then(|| Vec::with_capacity(usize::saturating_from(size.min(LIKELY_MOST))));
    let mut sniffer = sniff.then(Sniffer::default);
    let mut chunk = vec![0u8; CHUNK_BYTES];
    loop {
        let read = reader.read(&mut chunk)?;
        let Some(data) = chunk.get(..read).filter(|data| !data.is_empty()) else { break };
        hasher.update(data);
        if let Some(buffer) = kept.as_mut() {
            buffer.extend_from_slice(data);
        }
        if let Some(sniffer) = sniffer.as_mut() {
            sniffer.feed(data);
        }
    }
    let content = ContentHash::from_bytes(*hasher.finalize().as_bytes());
    Ok((content, kept, sniffer.and_then(Sniffer::moov)))
}

pub(crate) fn keeps_in_memory(item: &Item) -> bool {
    item.kind == sin_core::MediaKind::Photo && item.bytes <= MAX_PHOTO_BYTES
}

/// As much of a photo as its details take: all of it for the kinds that
/// may keep them anywhere, and for those that hold a clip.
pub(crate) fn start_of(reader: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(START_BYTES).read_to_end(&mut bytes)?;
    let early = [&[0xFF, 0xD8][..], b"II*\0", b"MM\0*"];
    if !early.iter().any(|start| bytes.starts_with(start)) || motion::promises_clip(&bytes) {
        reader.take(MAX_PHOTO_BYTES).read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

/// Whether to look in the file for what a video says of itself.
pub(crate) fn sniffs(item: &Item) -> bool {
    item.kind == sin_core::MediaKind::Video
}

pub(crate) fn describe(
    item: &Item,
    content: ContentHash,
    bytes: Option<&[u8]>,
    moov: Option<&[u8]>,
) -> Facts {
    let exif = bytes.and_then(exif_in);
    let length = bytes.map_or(item.bytes, |kept| u64::saturating_from(kept.len()));
    let video = moov.map(video::said).unwrap_or_default();
    let (local, universal) = exif.as_ref().map(times).unwrap_or_default();
    let whole = bytes.filter(|_| length >= item.bytes);
    Facts {
        bytes: length,
        local: local.or(video.local),
        fraction: exif.as_ref().and_then(fraction),
        utc: video.utc.or(universal),
        shape: bytes.and_then(|bytes| dimensions(item, bytes)),
        camera: exif.as_ref().and_then(camera).or(video.camera),
        place: exif.as_ref().and_then(place).or(video.place),
        live: exif.as_ref().and_then(crate::apple::live_id).or(video.live),
        said: bytes.and_then(|bytes| crate::said::said(bytes, exif.as_ref())),
        shot: exif.as_ref().and_then(crate::shot::shot),
        clip: whole.and_then(motion::clip),
        cut_short: whole.is_some_and(motion::is_cut_short),
        ..Facts::bare(item.relative.clone(), item.kind, content)
    }
}

/// When a photo was taken, by its own clock and in universal time.
fn times(exif: &exif::Exif) -> (Option<LocalSecond>, Option<UtcSecond>) {
    let local = taken(exif);
    (local, local.and_then(|local| universal(exif, local)))
}

fn taken(exif: &exif::Exif) -> Option<LocalSecond> {
    ascii(exif, Tag::DateTimeOriginal).and_then(|text| LocalSecond::parse_exif(&text))
}

fn fraction(exif: &exif::Exif) -> Option<Fraction> {
    ascii(exif, Tag::SubSecTimeOriginal).and_then(|text| Fraction::parse_exif(&text))
}

/// How far into its second the photo in `bytes` says it was taken.
pub(crate) fn fraction_in(bytes: &[u8]) -> Option<Fraction> {
    exif_in(bytes).as_ref().and_then(fraction)
}

/// The universal time of a photo whose Exif says its clock's offset, as
/// phones since about 2018 do (`+09:00`).
fn universal(exif: &exif::Exif, local: LocalSecond) -> Option<UtcSecond> {
    let text = ascii(exif, Tag::OffsetTimeOriginal).or_else(|| ascii(exif, Tag::OffsetTime))?;
    Some(UtcSecond::from_unix(local.unix() - offset_seconds(&text)?))
}

/// `+09:00` or `-05:30` in seconds.
fn offset_seconds(text: &str) -> Option<i64> {
    let text = text.trim().trim_end_matches('\0');
    let (sign, rest) = match text.strip_prefix('+') {
        Some(rest) => (1, rest),
        None => (-1, text.strip_prefix('-')?),
    };
    let (hours, minutes) = rest.split_once(':')?;
    let (hours, minutes) = (hours.parse::<u8>().ok()?, minutes.parse::<u8>().ok()?);
    (hours <= 14 && minutes < 60).then(|| sign * 60 * (60 * i64::from(hours) + i64::from(minutes)))
}

fn camera(exif: &exif::Exif) -> Option<Camera> {
    ascii(exif, Tag::Model).and_then(|model| Camera::parse(&model))
}

/// How big the picture is. The one a raw file starts with is often only a
/// small copy.
fn dimensions(item: &Item, bytes: &[u8]) -> Option<Dimensions> {
    let raw = MediaKind::is_raw(&item.relative).then(|| sin_raw::size(bytes)).flatten();
    let (width, height) = raw.or_else(|| {
        let size = imagesize::blob_size(bytes).ok()?;
        Some((u32::try_from(size.width).ok()?, u32::try_from(size.height).ok()?))
    })?;
    Dimensions::try_new(width, height)
}

/// A photo's EXIF, with what can be read of it when some of it is broken:
/// many programs leave a stray value behind, which harms nothing else.
///
/// A JPEG's is looked for in its header only: a JPEG without EXIF would
/// otherwise be read to its end.
#[must_use]
pub fn exif_in(bytes: &[u8]) -> Option<exif::Exif> {
    let mut reader = exif::Reader::new();
    reader.continue_on_error(true);
    let read = match crate::jpeg::header(bytes) {
        Some(header) => reader.read_raw(crate::jpeg::exif(header)?.to_vec()),
        None => sin_raw::details(bytes).map_or_else(
            || reader.read_from_container(&mut Cursor::new(bytes)),
            |tiff| reader.read_raw(tiff),
        ),
    };
    read.or_else(|error| error.distill_partial_result(|_| {})).ok()
}

fn place(exif: &exif::Exif) -> Option<Place> {
    let latitude = degrees(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, b'S')?;
    let longitude = degrees(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, b'W')?;
    let below = exif
        .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .is_some_and(|reference| reference == 1);
    let altitude = rationals(exif, Tag::GPSAltitude)
        .and_then(|parts| parts.first().map(exif::Rational::to_f64))
        .map(|metres| if below { -metres } else { metres });
    Place::try_new(latitude, longitude, altitude)
}

pub(crate) fn rationals(exif: &exif::Exif, tag: Tag) -> Option<&[exif::Rational]> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(parts) => Some(parts),
        _ => None,
    }
}

fn degrees(exif: &exif::Exif, tag: Tag, reference: Tag, negative: u8) -> Option<f64> {
    let parts = rationals(exif, tag)?;
    let scales = [1.0, 60.0, 3600.0];
    let value: f64 = parts.iter().zip(scales).map(|(part, scale)| part.to_f64() / scale).sum();
    let flipped = ascii(exif, reference)
        .is_some_and(|text| text.trim().as_bytes().first() == Some(&negative));
    (!parts.is_empty()).then_some(if flipped { -value } else { value })
}

pub(crate) fn ascii(exif: &exif::Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => {
            parts.first().map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_core::MediaKind;

    use super::*;

    fn item(kind: MediaKind, bytes: u64) -> Item {
        Item {
            relative: PathBuf::from("a"),
            kind,
            folder: PathBuf::new(),
            bytes,
            modified: None,
            crc: 0,
        }
    }

    #[test]
    fn photos_up_to_the_limit_are_kept_in_memory() {
        assert!(keeps_in_memory(&item(MediaKind::Photo, 0)));
        assert!(keeps_in_memory(&item(MediaKind::Photo, MAX_PHOTO_BYTES)));
        assert!(!keeps_in_memory(&item(MediaKind::Photo, MAX_PHOTO_BYTES + 1)));
    }

    #[test]
    fn only_a_photo_that_may_say_more_later_is_read_past_its_start() {
        let read = |start: &[u8]| {
            let rest = vec![0; usize::try_from(START_BYTES).expect("small")];
            let file = [start, &rest].concat();
            (start_of(&mut file.as_slice()).expect("read").len(), file.len())
        };
        let still = crate::fixture::with_app1(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2], b"a still");
        let start = usize::try_from(START_BYTES).expect("small");
        assert_eq!(read(&still).0, start);
        assert_eq!(read(b"II*\0").0, start);
        let moving = crate::fixture::with_app1(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2], b"MotionPhoto");
        for file in [&moving[..], b"\x89PNG"] {
            let (read, all) = read(file);
            assert_eq!(read, all);
        }
    }

    #[test]
    fn a_photo_read_in_full_says_whether_it_was_cut_short() {
        let cut = [0xFF, 0xD8, 0xFF, 0xDA, 0, 2];
        let content = ContentHash::from_bytes([1; 32]);
        let is_cut =
            |size| describe(&item(MediaKind::Photo, size), content, Some(&cut), None).cut_short;
        assert!(is_cut(6));
        assert!(!is_cut(7), "the rest of it was not read");
    }

    #[test]
    fn videos_are_never_kept_in_memory() {
        assert!(!keeps_in_memory(&item(MediaKind::Video, 10)));
    }

    #[test]
    fn hashing_keeps_the_bytes_only_when_asked() {
        let data = vec![7u8; CHUNK_BYTES * 2 + 5];
        let (hash, kept, _) =
            hash_keep_and_sniff(&mut data.as_slice(), (1, true), false).expect("read");
        assert_eq!(kept.as_deref(), Some(data.as_slice()));
        assert_eq!(hash, ContentHash::from_bytes(*blake3::hash(&data).as_bytes()));
        assert_eq!(
            hash_keep_and_sniff(&mut data.as_slice(), (1, false), false).expect("read").1,
            None
        );
    }

    #[test]
    fn a_description_without_bytes_trusts_the_listing_size() {
        let content = ContentHash::from_bytes([1; 32]);
        let facts = describe(&item(MediaKind::Video, 1234), content, None, None);
        assert_eq!(facts.bytes, 1234);
        assert!(facts.shape.is_none() && facts.camera.is_none() && facts.local.is_none());
    }

    /// A JPEG header holding these Exif texts.
    fn saying(texts: &[(Tag, &str)]) -> Vec<u8> {
        let fields: Vec<exif::Field> =
            texts.iter().map(|&(tag, text)| crate::fixture::text(tag, text)).collect();
        crate::fixture::with_exif(&[0xFF, 0xD8, 0xFF, 0xD9], &fields)
    }

    #[test]
    fn a_photo_saying_its_clocks_offset_gives_its_universal_time() {
        let taken = (Tag::DateTimeOriginal, "2024:03:15 10:20:30");
        let local = LocalSecond::parse_exif(taken.1).expect("a time").unix();
        let content = ContentHash::from_bytes([3; 32]);
        let utc_of = |texts: &[(Tag, &str)]| {
            let bytes = saying(texts);
            describe(&item(MediaKind::Photo, 1), content, Some(&bytes), None).utc
        };
        let tokyo = utc_of(&[taken, (Tag::OffsetTimeOriginal, "+09:00")]);
        assert_eq!(tokyo, Some(UtcSecond::from_unix(local - 9 * 3600)));
        let saved = utc_of(&[taken, (Tag::OffsetTime, "-05:30")]);
        assert_eq!(saved, Some(UtcSecond::from_unix(local + 5 * 3600 + 1800)), "when it was saved");
        assert_eq!(utc_of(&[taken]), None, "no offset");
        assert_eq!(utc_of(&[(Tag::OffsetTimeOriginal, "+09:00")]), None, "no time");
    }

    /// Details whose second part ends in a stray value where the next
    /// part's place belongs, as a widely used Python library writes them.
    fn with_a_stray_value(taken: &str) -> Vec<u8> {
        let first = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x87\x69\0\x04\0\0\0\x01\0\0\0\x1a\0\0\0\0";
        let second = b"\0\x01\x90\x03\0\x02\0\0\0\x14\0\0\0\x2c\x32\x30\x32\x34";
        let payload = [&first[..], second, taken.as_bytes(), b"\0"].concat();
        crate::fixture::with_app1(&[0xFF, 0xD8, 0xFF, 0xD9], &payload)
    }

    #[test]
    fn a_stray_value_in_a_photos_details_loses_nothing_else() {
        let taken = "2024:03:15 10:20:30";
        let bytes = with_a_stray_value(taken);
        let strict = exif::Reader::new().read_from_container(&mut Cursor::new(&bytes));
        assert!(strict.is_err(), "not every part can be read");
        let content = ContentHash::from_bytes([3; 32]);
        let facts = describe(&item(MediaKind::Photo, 1), content, Some(&bytes), None);
        assert_eq!(facts.local, LocalSecond::parse_exif(taken));
    }

    #[test]
    fn offsets_are_read_only_when_they_could_be_real() {
        assert_eq!(offset_seconds("+09:00"), Some(9 * 3600));
        assert_eq!(offset_seconds(" -03:30\0"), Some(-(3 * 3600 + 1800)));
        assert_eq!(offset_seconds("+14:00"), Some(14 * 3600));
        let far = "+-9223372036854775807:00";
        for wrong in ["+15:00", "+09:60", "09:00", "+0900", "", "+aa:bb", "   :  ", "+-9:00", far] {
            assert_eq!(offset_seconds(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn an_iphone_photo_gives_its_live_photo_identifier() {
        use crate::apple::tests::{ID, jpeg_with, note};
        let bytes = jpeg_with(&note(ID, true));
        let content = ContentHash::from_bytes([4; 32]);
        let facts = describe(&item(MediaKind::Photo, 1), content, Some(&bytes), None);
        assert_eq!(facts.live, sin_core::LiveId::parse(ID));
    }

    #[test]
    fn a_raw_file_gives_its_date_and_how_big_its_picture_is() {
        let describe = |name: &str, bytes: &[u8]| {
            let item = Item { relative: PathBuf::from(name), ..item(MediaKind::Photo, 1) };
            describe(&item, ContentHash::from_bytes([5; 32]), Some(bytes), None)
        };
        let taken = "2024:05:06 07:08:09";
        let jpeg = saying(&[(Tag::DateTimeOriginal, taken), (Tag::Model, "OM-1")]);
        let tiff = crate::jpeg::exif(&jpeg).expect("details");
        let olympus = describe("a.orf", &[b"MMOR", tiff.get(4..).expect("the rest")].concat());
        assert_eq!(olympus.local, LocalSecond::parse_exif(taken));
        assert_eq!(olympus.camera, Camera::parse("OM-1"));
        let dng = sin_raw::fixture::Dng::bayer(8, 6, sin_raw::fixture::RGGB, &[0; 48]).bytes();
        let size = |facts: Facts| facts.shape.map(|shape| (shape.width(), shape.height()));
        assert_eq!(size(describe("a.dng", &dng)), Some((8, 6)));
        assert_eq!(size(describe("a.tif", &dng)), None, "only a raw file's sensor counts");
    }

    #[test]
    fn avif_photos_give_their_exif_date_camera_and_size() {
        let avif = include_bytes!("../../sin-avif/tests/fixtures/turned.avif");
        let content = ContentHash::from_bytes([2; 32]);
        let facts = describe(&item(MediaKind::Photo, 1), content, Some(avif), None);
        assert_eq!(facts.local, LocalSecond::parse_exif("2024:05:06 07:08:09"));
        assert_eq!(facts.camera, Camera::parse("Test Camera"));
        let size = facts.shape.map(|shape| (shape.width(), shape.height()));
        assert_eq!(size, Some((48, 64)), "upright: the turn is counted");
    }
}
