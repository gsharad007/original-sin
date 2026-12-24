use std::fs;
use std::path::PathBuf;

use image::{DynamicImage, RgbImage};
use sin_catalog::develop::{Crop, Finish};
use sin_catalog::xmp;

use super::*;
use crate::export::{ExportItem, ExportOptions, copy_of};
use crate::watermark::Corner;

/// The setting of this name, if it was set.
fn set<'a>(making: &'a Making, name: &str) -> Option<&'a str> {
    making.settings.iter().find(|(set, _)| set == name).map(|(_, value)| value.as_str())
}

fn format(making: &Making) -> Format {
    let quality = || set(making, "Quality").and_then(|q| q.parse().ok()).expect("a quality");
    match set(making, "Format").expect("a format") {
        "JPEG" => Format::Jpeg { quality: quality() },
        "AVIF" => Format::Avif { quality: quality() },
        "PNG" => Format::Png,
        "WebP" => Format::WebP,
        other => panic!("{other} is not one made here"),
    }
}

/// Makes a copy again from the file in `folder` that holds its original's
/// bytes and from what the copy says alone.
fn made_again(folder: &Path, copy: &[u8]) -> Vec<u8> {
    let making = xmp::making_in(copy).expect("how it was made");
    let original = making.originals.first().expect("its original").clone();
    let mut files = fs::read_dir(folder).expect("folder").flatten().map(|entry| entry.path());
    let is_it = |file: &PathBuf| {
        fs::read(file).is_ok_and(|bytes| sin_engine::hash_of(&bytes) == original.content)
    };
    let found = files.find(is_it).expect("the original");
    let corner = |name| Corner::ALL.into_iter().find(|corner| corner.name() == name);
    let watermark = set(&making, "Watermark").map(|text| {
        let corner = set(&making, "Corner").and_then(corner).expect("a corner");
        Watermark { text: text.to_owned(), corner }
    });
    let options = ExportOptions {
        folder: PathBuf::new(),
        longest_side: set(&making, "LongestSide").and_then(|side| side.parse().ok()),
        format: format(&making),
        watermark,
    };
    let (rotation, develop) = (original.rotation, original.develop);
    let relative = found.strip_prefix(folder).expect("in it").to_path_buf();
    let item = ExportItem { relative, rotation, develop, file_name: String::new(), xmp: None };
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
    let (rotation, relative) = (Rotation::quarter_turns(3), PathBuf::from("a.jpg"));
    let item = ExportItem { relative, rotation, develop, file_name: String::new(), xmp: None };
    let mark = Watermark { text: "\u{a9} \"Ada\" <1>".into(), corner: Corner::TopRight };
    let kinds = [
        (Format::Jpeg { quality: 77 }, Some(120), Some(mark)),
        (Format::Avif { quality: 60 }, Some(64), None),
        (Format::Png, None, None),
        (Format::WebP, Some(99), None),
    ];
    let copies = kinds.map(|(format, longest_side, watermark)| {
        let options = ExportOptions { folder: PathBuf::new(), longest_side, format, watermark };
        copy_of(root.path(), &item, &options).expect("a copy")
    });
    assert_eq!(fs::read(root.path().join("a.jpg")).expect("read"), photo, "never touched");
    let moved = tempfile::tempdir().expect("temp");
    fs::rename(root.path().join("a.jpg"), moved.path().join("a.jpg")).expect("moved");
    for copy in copies {
        assert_eq!(made_again(moved.path(), &copy), copy);
    }
}
