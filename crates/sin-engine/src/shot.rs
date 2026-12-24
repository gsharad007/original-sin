//! How a camera was set for a photo, read from its Exif.

use std::io::{self, Read};

use exif::{Exif, In, Tag};
use sin_core::Shot;

use crate::probe::{ascii, exif_in, rationals};

/// How much of a photo is read for its Exif, which JPEG and TIFF keep at
/// the start.
const HEAD: u64 = 512 << 10;

/// The most of any other photo that is read for its Exif.
const MOST: u64 = 256 << 20;

/// How the camera was set, if the Exif says anything of it.
pub(crate) fn shot(exif: &Exif) -> Option<Box<Shot>> {
    let whole = |tag| exif.get_field(tag, In::PRIMARY)?.value.get_uint(0);
    let shot = Shot {
        lens: ascii(exif, Tag::LensModel).and_then(|name| named(&name)),
        iso: whole(Tag::PhotographicSensitivity).filter(|iso| *iso > 0),
        aperture: ratio(exif, Tag::FNumber),
        exposure: ratio(exif, Tag::ExposureTime),
        focal: ratio(exif, Tag::FocalLength),
        turned: whole(Tag::Orientation).is_some_and(|way| (5..=8).contains(&way)),
    };
    (shot != Shot::default()).then(|| Box::new(shot))
}

/// A ratio above nothing: a camera that does not know writes 0/0.
fn ratio(exif: &Exif, tag: Tag) -> Option<f64> {
    let ratio = rationals(exif, tag)?.first()?.to_f64();
    Some(ratio).filter(|ratio| ratio.is_finite() && *ratio > 0.0)
}

/// A lens's name; none for the blanks and dashes some cameras write when
/// they do not know it.
fn named(text: &str) -> Option<String> {
    let name = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    name.contains(char::is_alphanumeric).then(|| name.to_owned())
}

/// How the camera was set for the photo `reader` gives, reading no more of
/// it than it takes.
pub(crate) fn shot_in(reader: &mut dyn Read) -> io::Result<Option<Box<Shot>>> {
    let mut bytes = Vec::new();
    reader.take(HEAD).read_to_end(&mut bytes)?;
    let starts = [&[0xFF, 0xD8][..], b"II*\0", b"MM\0*"];
    if !starts.iter().any(|start| bytes.starts_with(start)) {
        reader.take(MOST).read_to_end(&mut bytes)?;
    }
    Ok(exif_in(&bytes).as_ref().and_then(shot))
}

#[cfg(test)]
pub(crate) mod tests;
