//! Copies for sharing: edited, resized, converted, turned the right way and
//! optionally watermarked. Originals are only read, and an existing file is
//! never overwritten.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::avif::AvifEncoder;
use image::{DynamicImage, ImageFormat};

use sin_catalog::{Develop, Rotation};
use sin_core::ContentHash;
use sin_engine::Cancel;

use crate::embed::embed;
use crate::record;
use crate::watermark::{Watermark, stamp};
use sin_imaging::develop::{developed, developed_deep};
use sin_imaging::files::create_free;
use sin_imaging::kept::each_counted;
use sin_imaging::picture::{decode, encode_jpeg, rotated};

/// How fast the AVIF encoder works, from 1 (smallest files) to 10. At 10 a
/// 2048-pixel photo took 2.8 s on four cores and came out a quarter the
/// size of a JPEG at quality 90; at 8 it took 9 s and was 10% smaller.
const AVIF_SPEED: u8 = 10;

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
    const fn holds_deep(self) -> bool {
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
pub fn encode(image: &DynamicImage, format: Format) -> Result<Vec<u8>, String> {
    let flat = without_alpha(image);
    let image = flat.as_ref().unwrap_or(image);
    let mut bytes = Cursor::new(Vec::new());
    let written = match format {
        Format::Jpeg { quality } => return Ok(encode_jpeg(image, quality)),
        Format::Png | Format::Original => image.write_to(&mut bytes, ImageFormat::Png),
        Format::WebP => image.write_to(&mut bytes, ImageFormat::WebP),
        Format::Tiff => image.write_to(&mut bytes, ImageFormat::Tiff),
        Format::Avif { quality } => image.write_with_encoder(AvifEncoder::new_with_speed_quality(
            &mut bytes, AVIF_SPEED, quality,
        )),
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
        other if other.color().has_alpha() => Some(other.to_rgb8().into()),
        _ => None,
    }
}

/// Whether a picture has more than 8 bits a channel.
fn is_deep(image: &DynamicImage) -> bool {
    image.color().bytes_per_pixel() > image.color().channel_count()
}

/// A photo to export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportItem {
    /// The photo, relative to the library.
    pub relative: PathBuf,
    /// How it is turned.
    pub rotation: Rotation,
    /// Its edits.
    pub develop: Develop,
    /// The copy's file name, numbered if the folder already has one of that
    /// name.
    pub file_name: String,
    /// An XMP packet for the copy to carry besides how it was made, if any;
    /// an original file is copied as it is.
    pub xmp: Option<String>,
}

/// Where and how photos are exported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    /// The folder the copies are written to.
    pub folder: PathBuf,
    /// The longest side of each copy in pixels; none keeps the size.
    pub longest_side: Option<u32>,
    /// The copies' format.
    pub format: Format,
    /// A mark to put on each copy, if any.
    pub watermark: Option<Watermark>,
}

/// Where one copy was written, or why it could not be.
pub type Exported = Result<PathBuf, String>;

/// Exports the photos below `root`, several at once, reporting how many are
/// done; each result is in the order of `items`, and the ones not started
/// when the work is stopped fail.
pub fn export(
    root: &Path,
    items: &[ExportItem],
    options: &ExportOptions,
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Vec<Exported> {
    if let Err(error) = fs::create_dir_all(&options.folder) {
        return items.iter().map(|_| Err(error.to_string())).collect();
    }
    let exported = each_counted(items, (cancel, report), |_, item| export_one(root, item, options));
    exported.into_iter().map(|done| done.unwrap_or_else(|| Err("cancelled".to_owned()))).collect()
}

fn export_one(root: &Path, item: &ExportItem, options: &ExportOptions) -> Exported {
    let output = copy_of(root, item, options)?;
    create_free(&options.folder, &item.file_name, &output).map_err(|e| e.to_string())
}

/// How a copy of the photo holding `content` would be made, as a short text
/// that changes when that, its edits, turn, name, details or the copy's
/// settings do.
#[must_use]
pub fn look_of(item: &ExportItem, content: ContentHash, options: &ExportOptions) -> String {
    let settings = (options.longest_side, options.format, &options.watermark);
    let said = format!("{content}|{item:?}|{settings:?}");
    let hex = blake3::hash(said.as_bytes()).to_hex();
    hex.get(..32).unwrap_or(&hex).to_owned()
}

/// A copy as the options make it, in memory: edited, sized, stamped,
/// encoded and saying how it was made, or the original file's bytes. The
/// options' folder is not used.
///
/// # Errors
///
/// Fails when the photo cannot be read or the copy cannot be encoded.
pub fn copy_of(root: &Path, item: &ExportItem, options: &ExportOptions) -> Result<Vec<u8>, String> {
    let source = root.join(&item.relative);
    let bytes = fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let copy = match options.format {
        Format::Original => return Ok(bytes),
        format => encode(&prepared(&bytes, &source, item, options)?, format)?,
    };
    let original = record::original(&item.relative, &bytes, (item.rotation, &item.develop));
    let how = (options.format, options.longest_side, options.watermark.as_ref());
    embed(&copy, item.xmp.as_deref(), &record::copy(original, how))
}

fn prepared(
    bytes: &[u8],
    source: &Path,
    item: &ExportItem,
    options: &ExportOptions,
) -> Result<DynamicImage, String> {
    let image =
        decode(bytes, source).ok_or_else(|| format!("{}: not a picture", source.display()))?;
    let (recipe, side) = (&item.develop, options.longest_side);
    let made = if options.format.holds_deep() && is_deep(&image) {
        DynamicImage::ImageRgba16(developed_deep(&image, recipe, side))
    } else {
        DynamicImage::ImageRgba8(developed(&image, recipe, side))
    };
    let mut image = rotated(made, item.rotation);
    match (&options.watermark, &mut image) {
        (Some(watermark), DynamicImage::ImageRgba16(pixels)) => stamp(pixels, watermark),
        (Some(watermark), DynamicImage::ImageRgba8(pixels)) => stamp(pixels, watermark),
        _ => {}
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, RgbImage};

    use super::*;
    use crate::watermark::Corner;

    fn setup() -> (tempfile::TempDir, tempfile::TempDir) {
        let root = tempfile::tempdir().expect("temp");
        let jpeg = encode_jpeg(&DynamicImage::ImageRgb8(RgbImage::new(400, 200)), 90);
        fs::write(root.path().join("a.jpg"), jpeg).expect("write");
        (root, tempfile::tempdir().expect("temp"))
    }

    fn item(name: &str, turns: u8) -> ExportItem {
        ExportItem {
            relative: "a.jpg".into(),
            rotation: Rotation::quarter_turns(turns),
            develop: Develop::default(),
            file_name: name.into(),
            xmp: None,
        }
    }

    fn run(root: &Path, items: &[ExportItem], options: &ExportOptions) -> Vec<Exported> {
        export(root, items, options, &Cancel::default(), &|_| {})
    }

    #[test]
    fn a_copy_looks_different_when_its_photo_or_settings_change() {
        let options = |side| ExportOptions {
            folder: PathBuf::from("anywhere"),
            longest_side: side,
            format: Format::Jpeg { quality: 80 },
            watermark: None,
        };
        let photo = ContentHash::from_bytes([1; 32]);
        let look_of = |item: &ExportItem, options: &ExportOptions| look_of(item, photo, options);
        let plain = look_of(&item("x.jpg", 0), &options(None));
        assert_eq!(plain.len(), 32);
        assert_eq!(plain, look_of(&item("x.jpg", 0), &options(None)));
        let moved = ExportOptions { folder: PathBuf::from("elsewhere"), ..options(None) };
        assert_eq!(plain, look_of(&item("x.jpg", 0), &moved), "the folder is not used");
        let captioned = ExportItem { xmp: Some("<x/>".into()), ..item("x.jpg", 0) };
        let changes = [
            look_of(&item("x.jpg", 1), &options(None)),
            look_of(&item("y.jpg", 0), &options(None)),
            look_of(&item("x.jpg", 0), &options(Some(100))),
            look_of(&captioned, &options(None)),
            super::look_of(&item("x.jpg", 0), ContentHash::from_bytes([2; 32]), &options(None)),
        ];
        assert!(changes.iter().all(|look| *look != plain));
    }

    #[test]
    fn copies_are_resized_turned_and_never_overwrite() {
        let (root, out) = setup();
        let options = ExportOptions {
            folder: out.path().join("share"),
            longest_side: Some(100),
            format: Format::Jpeg { quality: 80 },
            watermark: None,
        };
        let done = run(root.path(), &[item("x.jpg", 1), item("x.jpg", 0)], &options);
        let paths: Vec<PathBuf> = done.into_iter().map(|r| r.expect("exported")).collect();
        let sizes: Vec<_> =
            paths.iter().map(|p| image::image_dimensions(p).expect("dims")).collect();
        assert!(sizes.contains(&(50, 100)) && sizes.contains(&(100, 50)));
        assert_ne!(paths[0], paths[1]);
    }

    #[test]
    fn png_and_original_formats_work() {
        let (root, out) = setup();
        let png = ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format: Format::Png,
            watermark: None,
        };
        let made = run(root.path(), &[item("p.png", 2)], &png).remove(0).expect("png");
        assert_eq!(image::image_dimensions(made).expect("dims"), (400, 200));
        let same = ExportOptions { format: Format::Original, ..png };
        let copied = run(root.path(), &[item("o.jpg", 1)], &same).remove(0).expect("copy");
        assert_eq!(
            fs::read(copied).expect("read"),
            fs::read(root.path().join("a.jpg")).expect("read")
        );
        assert_eq!(Format::Original.extension(Path::new("a.HEIC")), "HEIC");
        assert_eq!(Format::Png.extension(Path::new("a.jpg")), "png");
        assert_eq!(Format::Avif { quality: 80 }.extension(Path::new("a.jpg")), "avif");
    }

    #[test]
    fn webp_and_tiff_copies_are_made_without_alpha_when_opaque() {
        let (root, out) = setup();
        let options = |format| ExportOptions {
            folder: out.path().into(),
            longest_side: Some(64),
            format,
            watermark: None,
        };
        for (format, name) in [(Format::WebP, "w.webp"), (Format::Tiff, "t.tif")] {
            let made =
                run(root.path(), &[item(name, 1)], &options(format)).remove(0).expect("made");
            let back = image::open(&made).expect("reads back");
            let shape = (back.width(), back.height(), back.color());
            assert_eq!(shape, (32, 64, image::ColorType::Rgb8));
            let extension = made.extension().and_then(|e| e.to_str()).unwrap_or("");
            assert_eq!(format.extension(Path::new("a.jpg")), extension);
        }
    }

    /// A 16-bit PNG, `d.png`, whose levels lie between those of bytes.
    fn deep_png(root: &Path) {
        let fine = image::ImageBuffer::<image::Rgb<u16>, Vec<u16>>::from_fn(40, 20, |x, _| {
            let level = 30_000 + u16::try_from(x).unwrap_or(0) * 3;
            image::Rgb([level, level, level])
        });
        DynamicImage::ImageRgb16(fine).save(root.join("d.png")).expect("deep png");
    }

    #[test]
    fn deep_photos_make_deep_png_and_tiff_copies_and_byte_photos_do_not() {
        let (root, out) = setup();
        deep_png(root.path());
        let options = |format| ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format,
            watermark: Some(Watermark { text: "Mine".into(), corner: Corner::BottomRight }),
        };
        for format in [Format::Png, Format::Tiff] {
            let name = format!("deep.{}", format.extension(Path::new("d.png")));
            let deep = ExportItem { relative: "d.png".into(), ..item(&name, 0) };
            let made = run(root.path(), &[deep], &options(format)).remove(0).expect("made");
            let back = image::open(&made).expect("reads back");
            assert_eq!(back.color(), image::ColorType::Rgb16, "{format:?}");
            assert!(back.to_rgb16().pixels().any(|p| p.0[0] % 257 != 0), "{format:?}");
        }
        let made = run(root.path(), &[item("b.png", 0)], &options(Format::Png)).remove(0);
        let back = image::open(made.expect("made")).expect("reads back");
        assert_eq!(back.color(), image::ColorType::Rgb8, "a JPEG's copy stays at 8 bits");
    }

    #[test]
    fn an_avif_copy_reads_back_through_the_apps_own_decoder() {
        let (root, out) = setup();
        let options = ExportOptions {
            folder: out.path().into(),
            longest_side: Some(64),
            format: Format::Avif { quality: 80 },
            watermark: None,
        };
        let made = run(root.path(), &[item("a.avif", 0)], &options).remove(0).expect("made");
        let back =
            sin_imaging::picture::decode(&fs::read(made).expect("read"), Path::new("a.avif"));
        let shape = back.map(|back| (back.width(), back.height(), back.color()));
        assert_eq!(shape, Some((64, 32, image::ColorType::Rgb8)), "reads back");
    }

    #[test]
    fn a_made_copy_carries_its_details_but_an_original_is_left_as_it_is() {
        let (root, out) = setup();
        let meta = sin_catalog::Meta { copyright: Some("\u{a9} Me".into()), ..Default::default() };
        let item = ExportItem { xmp: Some(sin_catalog::xmp::write(None, &meta)), ..item("c", 0) };
        let options = |format| ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format,
            watermark: None,
        };
        let made = copy_of(root.path(), &item, &options(Format::Png)).expect("made");
        let found = sin_catalog::xmp::embedded(&made).map(sin_catalog::xmp::read);
        assert_eq!(found.and_then(|meta| meta.copyright).as_deref(), Some("\u{a9} Me"));
        let original = copy_of(root.path(), &item, &options(Format::Original)).expect("copied");
        assert_eq!(original, fs::read(root.path().join("a.jpg")).expect("read"));
    }

    #[test]
    fn see_through_pixels_keep_their_alpha() {
        let mut rgba = image::RgbaImage::new(4, 4);
        rgba.put_pixel(1, 1, image::Rgba([10, 20, 30, 0]));
        let bytes = encode(&DynamicImage::ImageRgba8(rgba), Format::WebP).expect("encoded");
        let back = image::load_from_memory(&bytes).expect("reads back");
        assert_eq!(back.color(), image::ColorType::Rgba8);
        let png = encode(&DynamicImage::ImageRgb8(RgbImage::new(2, 2)), Format::Png).expect("png");
        assert_eq!(&png[1..4], b"PNG");
    }

    #[test]
    fn heic_photos_export_as_upright_jpegs() {
        let (root, out) = setup();
        let heic = include_bytes!("../../sin-imaging/tests/fixtures/turned.heic");
        fs::write(root.path().join("phone.heic"), heic).expect("write");
        let options = ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format: Format::Jpeg { quality: 90 },
            watermark: None,
        };
        let phone = ExportItem { relative: "phone.heic".into(), ..item("phone.jpg", 0) };
        let made = run(root.path(), &[phone], &options).remove(0).expect("converted");
        assert_eq!(image::image_dimensions(made).expect("a jpeg"), (64, 96));
    }

    #[test]
    fn failures_are_reported_per_photo() {
        let (root, out) = setup();
        fs::write(root.path().join("bad.jpg"), b"nope").expect("write");
        let options = ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format: Format::Jpeg { quality: 80 },
            watermark: None,
        };
        let bad = ExportItem { relative: "bad.jpg".into(), ..item("b.jpg", 0) };
        let gone = ExportItem { relative: "gone.jpg".into(), ..item("g.jpg", 0) };
        assert!(run(root.path(), &[bad, gone], &options).iter().all(Result::is_err));
        let cancel = Cancel::default();
        cancel.request();
        assert!(export(root.path(), &[item("c.jpg", 0)], &options, &cancel, &|_| {})[0].is_err());
        let blocked = ExportOptions { folder: root.path().join("a.jpg").join("x"), ..options };
        assert!(run(root.path(), &[item("d.jpg", 0)], &blocked)[0].is_err());
    }

    #[test]
    fn copies_carry_the_edits_and_the_watermark() {
        let (root, out) = setup();
        let options = ExportOptions {
            folder: out.path().into(),
            longest_side: None,
            format: Format::Png,
            watermark: Some(Watermark { text: "\u{a9} Ada".into(), corner: Corner::BottomRight }),
        };
        let crop = sin_catalog::develop::Crop::new(0.0, 0.0, 0.5, 1.0);
        let edited =
            ExportItem { develop: Develop { crop, ..Develop::default() }, ..item("e.png", 1) };
        let made = run(root.path(), &[edited], &options).remove(0).expect("png");
        let image = image::open(made).expect("open").to_rgba8();
        assert_eq!(image.dimensions(), (200, 200), "cropped to half, then turned");
        let mut corner = (150..200).flat_map(|y| (100..200).map(move |x| (x, y)));
        assert!(corner.any(|(x, y)| image.get_pixel(x, y).0[0] > 100), "light letters");
    }
}
