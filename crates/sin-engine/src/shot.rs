//! How a camera was set for a photo, read from its Exif.

use exif::{Exif, In, Tag};
use sin_core::Shot;

use crate::probe::{ascii, rationals};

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

#[cfg(test)]
pub(crate) mod tests;
