//! XMP sidecars: read what other tools wrote, write ours without losing theirs.

use crate::meta::Meta;
use crate::xml;

mod extended;
pub use extended::PART;

mod making;
pub use making::{continued, making, making_in, telling, told_in, untold};

mod said;

pub use said::said;

mod regions;
mod write;
pub use write::{for_copy, is_packet, write};

mod found;
use found::{Found, Value, descriptions, fields};

pub(crate) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const X: &str = "adobe:ns:meta/";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const XMP_RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const LR: &str = "http://ns.adobe.com/lightroom/1.0/";
const DIGIKAM: &str = "http://www.digikam.org/ns/1.0/";
const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const MWG_RS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";
const ST_AREA: &str = "http://ns.adobe.com/xmp/sType/Area#";
const SIN: &str = "https://github.com/gsharad007/original-sin/ns/1.0/";
const PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const TIFF: &str = "http://ns.adobe.com/tiff/1.0/";

const MANAGED: [(&str, &str); 23] = [
    (XMP, "Rating"),
    (XMP, "Label"),
    (XMP_RIGHTS, "Marked"),
    (DC, "subject"),
    (DC, "description"),
    (DC, "creator"),
    (DC, "rights"),
    (PHOTOSHOP, "Instructions"),
    (LR, "hierarchicalSubject"),
    (DIGIKAM, "TagsList"),
    (EXIF, "GPSLatitude"),
    (EXIF, "GPSLongitude"),
    (EXIF, "GPSAltitude"),
    (EXIF, "GPSAltitudeRef"),
    (EXIF, "GPSVersionID"),
    (EXIF, "DateTimeOriginal"),
    (MWG_RS, "Regions"),
    (SIN, "Favorite"),
    (SIN, "Flag"),
    (SIN, "Rotation"),
    (SIN, "People"),
    (SIN, "Recipe"),
    (SIN, "Taken"),
];

const PREFIXES: [(&str, &str); 11] = [
    ("xmp", XMP),
    ("xmpRights", XMP_RIGHTS),
    ("dc", DC),
    ("photoshop", PHOTOSHOP),
    ("lr", LR),
    ("digiKam", DIGIKAM),
    ("exif", EXIF),
    ("mwg-rs", MWG_RS),
    ("stArea", ST_AREA),
    ("sin", SIN),
    ("rdf", RDF),
];

const SKELETON: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Original Sin\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n";

/// `DDD,MM.mmK`, `DDD,MM,SSK` or a plain signed decimal.
pub(crate) fn coordinate(text: &str) -> Option<f64> {
    let text = text.trim();
    let last = text.chars().last()?;
    let sign = match last.to_ascii_uppercase() {
        'S' | 'W' => -1.0,
        'N' | 'E' => 1.0,
        _ => return text.parse().ok(),
    };
    let body = text.strip_suffix(last)?;
    let parts: Vec<f64> = body.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let value =
        parts.iter().zip([1.0, 60.0, 3600.0]).map(|(part, scale)| part / scale).sum::<f64>();
    (!parts.is_empty() && parts.len() <= 3).then_some(sign * value)
}

pub(crate) fn coordinate_text(value: f64, positive: char, negative: char) -> String {
    let hemisphere = if value < 0.0 { negative } else { positive };
    let magnitude = value.abs();
    let degrees = magnitude.trunc();
    format!("{degrees:.0},{:.6}{hemisphere}", (magnitude - degrees) * 60.0)
}

/// Reads the metadata from an XMP packet or sidecar. Unknown content is ignored.
#[must_use]
pub fn read(text: &str) -> Meta {
    let Some(document) = xml::parse(text) else { return Meta::default() };
    let mut found = Found::default();
    for description in descriptions(&document) {
        for (name, value) in fields(description) {
            found.take(name, &value);
        }
    }
    found.finish()
}

/// The first XMP packet embedded in a photo, if any: a JPEG's, PNG's,
/// TIFF's, raw file's, HEIC's or WebP's.
#[must_use]
pub fn embedded(bytes: &[u8]) -> Option<&str> {
    let (packet, _) = first_packet(bytes)?;
    std::str::from_utf8(packet).ok()
}

/// Every XMP packet embedded in a photo, in the order they lie. One may
/// belong to another picture inside it, such as an HDR gain map.
pub fn packets(bytes: &[u8]) -> impl Iterator<Item = &str> {
    let mut rest = bytes;
    let next = move || {
        let (packet, after) = first_packet(rest)?;
        rest = after;
        Some(packet)
    };
    std::iter::from_fn(next).filter_map(|packet| std::str::from_utf8(packet).ok())
}

/// The first packet, and the bytes after it.
fn first_packet(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    const END: &[u8] = b"</x:xmpmeta>";
    let start = memchr::memmem::find(bytes, b"<x:xmpmeta")?;
    let end = start + memchr::memmem::find(bytes.get(start..)?, END)? + END.len();
    Some((bytes.get(start..end)?, bytes.get(end..)?))
}

#[cfg(test)]
mod tests;
