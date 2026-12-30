use std::fs;
use std::path::PathBuf;

use image::{DynamicImage, RgbImage};
use sin_catalog::develop::{Crop, Finish};
use sin_catalog::xmp;

use super::*;
use crate::export::{Effort, ExportItem, ExportOptions, copy_of};
use crate::watermark::Corner;

/// Makes a copy again from the file in `folder` that holds its original's
/// bytes and from what the copy says alone.
fn made_again(folder: &Path, copy: &[u8]) -> Vec<u8> {
    let told = xmp::told_in(copy).expect("a packet");
    let making = xmp::making(&told).expect("how it was made");
    let original = making.originals.first().expect("its original").clone();
    let mut files = fs::read_dir(folder).expect("folder").flatten().map(|entry| entry.path());
    let is_it = |file: &PathBuf| {
        fs::read(file).is_ok_and(|bytes| sin_engine::hash_of(&bytes) == original.content)
    };
    let found = files.find(is_it).expect("the original");
    let (format, longest_side, watermark) = how(&making).expect("how");
    let options = ExportOptions {
        folder: PathBuf::new(),
        longest_side,
        format,
        watermark,
        effort: Effort::default(),
    };
    let (rotation, develop) = (original.rotation, original.develop);
    let relative = found.strip_prefix(folder).expect("in it").to_path_buf();
    let item = ExportItem {
        relative,
        rotation,
        develop,
        file_name: String::new(),
        xmp: xmp::untold(&told),
    };
    copy_of(folder, &item, &options).expect("made again")
}

#[test]
fn a_copy_is_made_again_byte_for_byte_from_its_original_and_what_it_says() {
    let root = tempfile::tempdir().expect("temp");
    let level = |at: u32| u8::try_from(at % 256).unwrap_or_default();
    let photo = RgbImage::from_fn(300, 200, |x, y| image::Rgb([level(x), level(y), level(x * y)]));
    let photo = sin_imaging::picture::encode_jpeg(&DynamicImage::ImageRgb8(photo), 90);
    fs::write(root.path().join("a.jpg"), &photo).expect("photo");
    let develop = Develop {
        crop: Crop::new(0.123, 0.05, 0.9, 0.777),
        straighten: 13,
        exposure: 21,
        finish: Finish::Sepia,
        ..Develop::default()
    };
    let meta = sin_catalog::Meta { caption: Some("Rome & \u{e9}".into()), ..Default::default() };
    let said = Some(xmp::write(None, &meta));
    let (rotation, relative) = (Rotation::quarter_turns(3), PathBuf::from("a.jpg"));
    let item = ExportItem { relative, rotation, develop, file_name: String::new(), xmp: said };
    let mark = Watermark { text: "\u{a9} \"Ada\" <1>".into(), corner: Corner::TopRight };
    let kinds = [
        (Format::Jpeg { quality: 77 }, Some(120), Some(mark)),
        (Format::Avif { quality: 60 }, Some(64), None),
        (Format::Png, None, None),
        (Format::WebP, Some(99), None),
        (Format::Tiff, Some(300), None),
    ];
    let copies = kinds.map(|(format, longest_side, watermark)| {
        let options = ExportOptions {
            folder: PathBuf::new(),
            longest_side,
            format,
            watermark,
            effort: Effort::default(),
        };
        copy_of(root.path(), &item, &options).expect("a copy")
    });
    assert_eq!(fs::read(root.path().join("a.jpg")).expect("read"), photo, "never touched");
    let moved = tempfile::tempdir().expect("temp");
    fs::rename(root.path().join("a.jpg"), moved.path().join("a.jpg")).expect("moved");
    for copy in copies {
        assert_eq!(made_again(moved.path(), &copy), copy);
    }
}

#[test]
fn a_record_of_a_copy_this_version_would_not_make_is_refused() {
    let content = sin_core::ContentHash::from_bytes([1; 32]);
    let made = |how| copy(Original::whole(Path::new("a.jpg"), content), how);
    let small = made((Format::Jpeg { quality: 90 }, Some(2048), None));
    let small = small.with("Thumbnail", &480);
    assert_eq!(how(&small), Some((Format::Jpeg { quality: 90 }, Some(480), None)));
    let mark = Watermark { text: "Ada".into(), corner: Corner::Centre };
    let marked = Some(mark.clone());
    let png = made((Format::Png, None, Some(&mark)));
    assert_eq!(how(&png), Some((Format::Png, None, marked)));
    let without = |gone: &str| {
        let settings = png.settings.iter().filter(|(name, _)| name != gone).cloned().collect();
        Making { settings, ..png.clone() }
    };
    assert_eq!((how(&without("Corner")), how(&without("Format"))), (None, None));
    assert_eq!(how(&made((Format::Jpeg { quality: 0 }, None, None))), None);
    assert_eq!(how(&made((Format::Png, Some(0), None))), None);
    assert_eq!(how(&made((Format::Original, None, None))), None);
}
