//! What a photo says of itself: the stars, tags, captions, people and
//! credits other programs wrote into it, read while its bytes are in hand
//! for hashing.
//!
//! Three places hold them. The XMP packet, written by Lightroom, Windows,
//! digiKam and most programs since; the IPTC record, written by Picasa,
//! Photoshop and older programs; and the tags Windows XP added to EXIF. The
//! packet is believed first, and the others fill what it leaves unsaid. In
//! a JPEG only the header before the picture is searched, so a second
//! picture inside it, such as a phone's HDR gain map, does not count.

use exif::{Context, Exif, In, Tag, Value};
use sin_catalog::xmp;
use sin_core::Said;

use crate::jpeg;

/// What a photo's bytes say of it, if anything this app keeps.
#[must_use]
pub fn said_in(bytes: &[u8]) -> Option<Said> {
    said(bytes, crate::probe::read_exif(bytes).as_ref()).map(|said| *said)
}

/// What `bytes` say of the photo, if anything this app keeps.
pub(crate) fn said(bytes: &[u8], exif: Option<&Exif>) -> Option<Box<Said>> {
    let header = jpeg::header(bytes);
    let mut said = packet(bytes, header, exif).map(xmp::said).unwrap_or_default();
    let iptc = header.and_then(photoshop).or_else(|| exif.and_then(tiff_iptc));
    said.fill(iptc.map(|record| iim(&record)).unwrap_or_default());
    said.fill(exif.map(windows).unwrap_or_default());
    said.creator = said.creator.filter(|name| !is_placeholder(name));
    said.copyright = said.copyright.filter(|notice| !is_placeholder(notice));
    (!said.is_empty()).then(|| Box::new(said))
}

/// Whether a credit is a camera's or a converter's stand-in, such as
/// "unknown", rather than a name.
fn is_placeholder(text: &str) -> bool {
    const STAND_INS: [&str; 7] = ["unknown", "none", "n/a", "-", "copyright", "(c)", "\u{a9}"];
    STAND_INS.iter().any(|stand_in| text.trim().eq_ignore_ascii_case(stand_in))
}

/// A photo's XMP packet: in a JPEG's header, in a TIFF's or TIFF-based raw
/// file's tag 700, or anywhere in the other kinds, where the first that
/// says something is taken: an HDR gain map's packet may come before the
/// photo's.
fn packet<'a>(
    bytes: &'a [u8],
    header: Option<&'a [u8]>,
    exif: Option<&'a Exif>,
) -> Option<&'a str> {
    let is_tiff = bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*");
    match (header, exif.filter(|_| is_tiff)) {
        (Some(header), _) => xmp::embedded(header),
        (None, Some(exif)) => match &exif.get_field(Tag(Context::Tiff, 700), In::PRIMARY)?.value {
            Value::Byte(text) | Value::Undefined(text, _) => xmp::embedded(text),
            _ => None,
        },
        (None, None) => xmp::packets(bytes).find(|packet| !xmp::said(packet).is_empty()),
    }
}

/// The IPTC record in a JPEG header's Photoshop segment.
fn photoshop(header: &[u8]) -> Option<Vec<u8>> {
    jpeg::segments(header).find_map(|(marker, payload)| {
        let resources = payload.strip_prefix(b"Photoshop 3.0\0").filter(|_| marker == 0xED)?;
        resource(resources, 0x0404).map(<[u8]>::to_vec)
    })
}

/// One of Photoshop's image resources by its number.
fn resource(mut resources: &[u8], wanted: u16) -> Option<&[u8]> {
    while let Some(rest) = resources.strip_prefix(b"8BIM") {
        let (id, data, next) = resource_at(rest)?;
        if id == wanted {
            return Some(data);
        }
        resources = next;
    }
    None
}

/// The id and data of the resource `rest` starts with, and what follows
/// it.
fn resource_at(rest: &[u8]) -> Option<(u16, &[u8], &[u8])> {
    let id = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]);
    let name = usize::from(*rest.get(2)?);
    let after_name = 2 + (1 + name).next_multiple_of(2);
    let size: [u8; 4] = rest.get(after_name..after_name + 4)?.try_into().ok()?;
    let size = usize::try_from(u32::from_be_bytes(size)).ok()?;
    let start = after_name + 4;
    let data = rest.get(start..start.checked_add(size)?)?;
    Some((id, data, rest.get(start + size.next_multiple_of(2)..).unwrap_or_default()))
}

/// The IPTC record a TIFF or raw file keeps in its tag 33723.
fn tiff_iptc(exif: &Exif) -> Option<Vec<u8>> {
    match &exif.get_field(Tag(Context::Tiff, 0x83BB), In::PRIMARY)?.value {
        Value::Undefined(bytes, _) | Value::Byte(bytes) => Some(bytes.clone()),
        Value::Long(words) if exif.little_endian() => {
            Some(words.iter().flat_map(|w| w.to_le_bytes()).collect())
        }
        Value::Long(words) => Some(words.iter().flat_map(|w| w.to_be_bytes()).collect()),
        _ => None,
    }
}

/// What an IPTC record says: keywords, caption, by-line and copyright.
fn iim(record: &[u8]) -> Said {
    let (utf8, fields) = datasets(record);
    let text = |value: &[u8]| tidy(&decode(value, utf8));
    let all = |wanted: u8| {
        fields.iter().filter(move |(d, _)| *d == wanted).filter_map(move |(_, v)| text(v))
    };
    Said {
        tags: all(25).collect(),
        caption: all(120).next(),
        creator: Some(all(80).collect::<Vec<_>>().join("; ")).filter(|c| !c.is_empty()),
        copyright: all(116).next(),
        ..Said::default()
    }
}

/// Whether an IPTC record says it is UTF-8, and its application
/// record's datasets by number.
fn datasets(record: &[u8]) -> (bool, Vec<(u8, &[u8])>) {
    let mut utf8 = false;
    let mut fields: Vec<(u8, &[u8])> = Vec::new();
    let mut at = 0;
    while let Some(&[0x1C, number, dataset, high, low]) = record.get(at..at + 5) {
        let length = usize::from(u16::from_be_bytes([high, low]));
        if length & 0x8000 != 0 {
            break;
        }
        let Some(value) = record.get(at + 5..at + 5 + length) else { break };
        match (number, dataset) {
            (1, 90) => utf8 = value == b"\x1b%G",
            (2, _) => fields.push((dataset, value)),
            _ => {}
        }
        at += 5 + length;
    }
    (utf8, fields)
}

/// IPTC text: UTF-8 when the record says so or it reads as such, Latin-1
/// otherwise.
fn decode(bytes: &[u8], utf8: bool) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) if utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// What Windows wrote in EXIF: its stars and its keywords, comment, title
/// and authors, with the camera owner's artist and copyright.
fn windows(exif: &Exif) -> Said {
    let tiff = |number: u16| exif.get_field(Tag(Context::Tiff, number), In::PRIMARY);
    let wide = |number: u16| match &tiff(number)?.value {
        Value::Byte(bytes) | Value::Undefined(bytes, _) => tidy(&utf16(bytes)),
        _ => None,
    };
    let ascii = |tag: Tag| match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => parts.first().and_then(|p| tidy(&String::from_utf8_lossy(p))),
        _ => None,
    };
    let stars = tiff(0x4746).and_then(|field| field.value.get_uint(0)).unwrap_or(0);
    let keywords = wide(0x9C9E).unwrap_or_default();
    Said {
        stars: u8::try_from(stars.min(5)).unwrap_or(0),
        tags: keywords.split(';').filter_map(tidy).collect(),
        caption: wide(0x9C9C).or_else(|| wide(0x9C9B)),
        creator: wide(0x9C9D).or_else(|| ascii(Tag::Artist)),
        copyright: ascii(Tag::Copyright),
        ..Said::default()
    }
}

/// Little-endian UTF-16 up to its first nul.
fn utf16(bytes: &[u8]) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| u16::from_le_bytes(pair));
    char::decode_utf16(units.take_while(|&unit| unit != 0))
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn tidy(text: &str) -> Option<String> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests;
