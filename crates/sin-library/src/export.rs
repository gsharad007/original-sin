//! Copies for sharing: edited, resized, converted, turned the right way and
//! optionally watermarked. Originals are only read, and an existing file is
//! never overwritten.

use std::fs;
use std::path::{Path, PathBuf};

use image::DynamicImage;
use rayon::prelude::*;
use sin_catalog::{Develop, Rotation};
use sin_engine::Cancel;

use crate::develop::developed;
use crate::files::{create_new, free_name};
use crate::picture::{decode, encode_jpeg, encode_png, rotated};
use crate::watermark::{Watermark, stamp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jpeg {
        quality: u8,
    },
    Png,
    /// The file exactly as it is: no edits, resizing or watermark.
    Original,
}

impl Format {
    pub fn extension(self, original: &Path) -> &str {
        match self {
            Self::Jpeg { .. } => "jpg",
            Self::Png => "png",
            Self::Original => original.extension().and_then(|e| e.to_str()).unwrap_or("bin"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportItem {
    pub relative: PathBuf,
    pub rotation: Rotation,
    pub develop: Develop,
    pub file_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    pub folder: PathBuf,
    pub longest_side: Option<u32>,
    pub format: Format,
    pub watermark: Option<Watermark>,
}

pub type Exported = Result<PathBuf, String>;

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
    let done = std::sync::atomic::AtomicUsize::new(0);
    items
        .par_iter()
        .map(|item| {
            if cancel.is_requested() {
                return Err("cancelled".to_owned());
            }
            let result = export_one(root, item, options);
            report(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
            result
        })
        .collect()
}

fn export_one(root: &Path, item: &ExportItem, options: &ExportOptions) -> Exported {
    let source = root.join(&item.relative);
    let bytes = fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let output = match options.format {
        Format::Original => bytes,
        Format::Jpeg { quality } => {
            encode_jpeg(&prepared(&bytes, &source, item, options)?, quality)
        }
        Format::Png => encode_png(&prepared(&bytes, &source, item, options)?),
    };
    let target = free_name(&options.folder, &item.file_name);
    create_new(&target, &output).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(target)
}

fn prepared(
    bytes: &[u8],
    source: &Path,
    item: &ExportItem,
    options: &ExportOptions,
) -> Result<DynamicImage, String> {
    let image =
        decode(bytes, source).ok_or_else(|| format!("{}: not a picture", source.display()))?;
    let image = DynamicImage::ImageRgba8(developed(&image, &item.develop, options.longest_side));
    let mut image = rotated(image, item.rotation).into_rgba8();
    if let Some(watermark) = &options.watermark {
        stamp(&mut image, watermark);
    }
    Ok(DynamicImage::ImageRgba8(image))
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
        }
    }

    fn run(root: &Path, items: &[ExportItem], options: &ExportOptions) -> Vec<Exported> {
        export(root, items, options, &Cancel::default(), &|_| {})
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
    }

    #[test]
    fn heic_photos_export_as_upright_jpegs() {
        let (root, out) = setup();
        let heic = include_bytes!("../tests/fixtures/turned.heic");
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
            watermark: Some(Watermark { text: "© Ada".into(), corner: Corner::BottomRight }),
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
