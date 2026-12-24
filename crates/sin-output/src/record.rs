//! What a copy of a photo says of how it was made, so that it can be made
//! again from the original.

use std::fmt::Display;
use std::path::Path;

use sin_catalog::{Develop, Making, Original, Rotation};

use crate::export::Format;
use crate::watermark::Watermark;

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
    let making = Making::new("copy", vec![original]).with("Format", &name);
    let making = set(set(making, "Quality", quality), "LongestSide", side);
    let Some(mark) = watermark else { return making };
    making.with("Watermark", &mark.text).with("Corner", &mark.corner.name())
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
