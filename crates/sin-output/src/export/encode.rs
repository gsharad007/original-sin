//! A picture made into a file of its format.

use std::io::Cursor;
use std::path::Path;

use image::codecs::avif::AvifEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageFormat};
use sin_imaging::picture::encode_jpeg;

/// Where a file is written until it is whole.
type File<'a> = &'a mut Cursor<Vec<u8>>;

/// How long to take over a copy to make its file smaller. Its pixels are
/// the same, or for AVIF as good, whichever it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    /// As quick as can be.
    Quick,
    /// Smaller where that takes little longer.
    #[default]
    Balanced,
    /// As small as can be had without waiting many times as long.
    Small,
}

impl Effort {
    /// How hard a PNG is pressed together. A photo of 2048 pixels took 43 ms,
    /// 0.12 s and 1.2 s and 6.1, 4.6 and 4.2 MB, on one of four 2.3 GHz
    /// cores.
    fn png(self, out: File<'_>) -> PngEncoder<File<'_>> {
        let how = match self {
            Self::Quick => CompressionType::Fast,
            Self::Balanced => CompressionType::Level(2),
            Self::Small => CompressionType::Level(9),
        };
        PngEncoder::new_with_quality(out, how, FilterType::Adaptive)
    }

    /// How fast the AVIF encoder works, from 1 to 10. The same photo took
    /// 2.1 to 3.0 s on the four cores at 10 and 3.3 to 3.5 s at 9, and was 5%
    /// smaller; at 6 to 8 it took three times as long and was no smaller.
    fn avif(self, out: File<'_>, quality: u8) -> AvifEncoder<File<'_>> {
        let speed = if matches!(self, Self::Small) { 9 } else { 10 };
        AvifEncoder::new_with_speed_quality(out, speed, quality)
    }
}

/// The file format of an exported copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// JPEG: small files that every program opens.
    Jpeg {
        /// From 1 to 100: higher keeps more detail in larger files.
        quality: u8,
    },
    /// PNG without loss.
    Png,
    /// WebP without loss: every pixel kept, usually smaller than PNG.
    WebP,
    /// AVIF: much smaller files than JPEG, but slow to make.
    Avif {
        /// From 1 to 100: higher keeps more detail in larger files.
        quality: u8,
    },
    /// TIFF without loss, for print shops and other editors.
    Tiff,
    /// The file exactly as it is: no edits, resizing or watermark.
    Original,
}

impl Format {
    /// Whether a copy in this format can keep 16 bits a channel.
    pub(super) const fn holds_deep(self) -> bool {
        matches!(self, Self::Png | Self::Tiff)
    }

    /// The extension a copy in this format gets; an original keeps
    /// `original`'s.
    #[must_use]
    pub fn extension(self, original: &Path) -> &str {
        match self {
            Self::Jpeg { .. } => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Avif { .. } => "avif",
            Self::Tiff => "tif",
            Self::Original => original.extension().and_then(|e| e.to_str()).unwrap_or("bin"),
        }
    }
}

/// A picture in a format other than the original's. A picture with no
/// see-through pixels is written without an alpha channel.
///
/// # Errors
///
/// Fails when the format cannot be encoded.
pub fn encode(image: &DynamicImage, format: Format, effort: Effort) -> Result<Vec<u8>, String> {
    if let Format::Jpeg { quality } = format {
        return Ok(encode_jpeg(image, quality));
    }
    let flat = without_alpha(image);
    let image = flat.as_ref().unwrap_or(image);
    let mut bytes = Cursor::new(Vec::new());
    let written = match format {
        Format::WebP => image.write_to(&mut bytes, ImageFormat::WebP),
        Format::Tiff => image.write_to(&mut bytes, ImageFormat::Tiff),
        Format::Avif { quality } => image.write_with_encoder(effort.avif(&mut bytes, quality)),
        _ => image.write_with_encoder(effort.png(&mut bytes)),
    };
    written.map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

/// The picture without its alpha channel, at the same depth, if it has one
/// that hides nothing.
fn without_alpha(image: &DynamicImage) -> Option<DynamicImage> {
    match image {
        DynamicImage::ImageRgba8(rgba) => {
            rgba.pixels().all(|pixel| pixel.0[3] == u8::MAX).then(|| image.to_rgb8().into())
        }
        DynamicImage::ImageRgba16(rgba) => {
            rgba.pixels().all(|pixel| pixel.0[3] == u16::MAX).then(|| image.to_rgb16().into())
        }
        _ => None,
    }
}

/// Whether a picture has more than 8 bits a channel.
pub(super) fn is_deep(image: &DynamicImage) -> bool {
    image.color().bytes_per_pixel() > image.color().channel_count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_is_what_it_says_it_is() {
        let picture = DynamicImage::new_rgb8(16, 16);
        let kind = |format| {
            let bytes = encode(&picture, format, Effort::Quick).expect("made");
            image::guess_format(&bytes).expect("a kind")
        };
        assert_eq!(kind(Format::Jpeg { quality: 80 }), ImageFormat::Jpeg);
        assert_eq!(kind(Format::Avif { quality: 80 }), ImageFormat::Avif);
        assert_eq!(kind(Format::Png), ImageFormat::Png);
        assert_eq!(kind(Format::WebP), ImageFormat::WebP);
        assert_eq!(kind(Format::Tiff), ImageFormat::Tiff);
        let deep = [Format::WebP, Format::Avif { quality: 80 }, Format::Jpeg { quality: 80 }];
        assert!(deep.into_iter().all(|format| !format.holds_deep()));
        assert!(Format::Png.holds_deep() && Format::Tiff.holds_deep());
    }
}
