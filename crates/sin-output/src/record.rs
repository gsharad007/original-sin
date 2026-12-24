//! What a copy of a photo says of how it was made, so that it can be made
//! again from the original, and what is read back from it to do so.

use std::fmt::Display;
use std::num::NonZeroU32;
use std::path::Path;

use sin_catalog::{Develop, Making, Original, Rotation};

use crate::export::Format;
use crate::watermark::{Corner, Watermark};

/// What a copy says it is.
pub const WHAT: &str = "copy";

/// How a copy is made: its format, its longest side, and the mark on it.
pub type How<'a> = (Format, Option<u32>, Option<&'a Watermark>);

/// The photo at `path`, whose file holds `bytes`, turned and edited so.
#[must_use]
pub fn original(path: &Path, bytes: &[u8], edits: (Rotation, &Develop)) -> Original {
    let (rotation, develop) = edits;
    Original::new(path, sin_engine::hash_of(bytes), (rotation, develop.clone()))
}

/// A copy of the photo, made so.
#[must_use]
pub fn copy(original: Original, (format, side, watermark): How<'_>) -> Making {
    let (name, quality) = named(format);
    let making = Making::new(WHAT, vec![original]).with("Format", &name);
    let making = set(set(making, "Quality", quality), "LongestSide", side);
    let Some(mark) = watermark else { return making };
    making.with("Watermark", &mark.text).with("Corner", &mark.corner.name())
}

/// How a copy was made, read back from what it says; none if that is not
/// how this version makes one.
///
/// A gallery's thumbnail was made from its large copy, and is made again
/// at its own size.
#[must_use]
pub fn how(making: &Making) -> Option<(Format, Option<u32>, Option<Watermark>)> {
    let sized = |name| making.text(name).map(str::parse::<NonZeroU32>).transpose().ok();
    let side = sized("Thumbnail")?.or(sized("LongestSide")?);
    let watermark = match making.text("Watermark") {
        Some(text) => Some(Watermark { text: text.to_owned(), corner: corner(making)? }),
        None => None,
    };
    Some((format(making)?, side.map(NonZeroU32::get), watermark))
}

fn corner(making: &Making) -> Option<Corner> {
    let named = making.text("Corner")?;
    Corner::ALL.into_iter().find(|corner| corner.name() == named)
}

fn format(making: &Making) -> Option<Format> {
    let quality = making.value("Quality").filter(|quality| (1..=100).contains(quality));
    let graded = quality.map(|quality| [Format::Jpeg { quality }, Format::Avif { quality }]);
    let lossless = [Format::Png, Format::WebP, Format::Tiff];
    let mut formats = graded.into_iter().flatten().chain(lossless);
    formats.find(|format| Some(named(*format).0) == making.text("Format"))
}

fn set(making: Making, name: &str, value: Option<impl Display>) -> Making {
    match value {
        Some(value) => making.with(name, &value),
        None => making,
    }
}

/// What a format is called, and the quality it is made at if it has one.
const fn named(format: Format) -> (&'static str, Option<u8>) {
    match format {
        Format::Jpeg { quality } => ("JPEG", Some(quality)),
        Format::Png => ("PNG", None),
        Format::WebP => ("WebP", None),
        Format::Avif { quality } => ("AVIF", Some(quality)),
        Format::Tiff => ("TIFF", None),
        Format::Original => ("Original", None),
    }
}

#[cfg(test)]
mod tests;
