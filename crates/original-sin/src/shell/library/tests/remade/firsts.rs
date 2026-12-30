//! The originals, and one of everything the app makes of them.

use sin_catalog::Area;
use sin_output::made::{Origin, Source};
use sin_stitch::collage::CollageOptions;
use sin_video::grow::{GrowOptions, Grown, Pace};
use sin_video::slideshow::{Size, SlideshowOptions};
use sin_video::trim::Cut;

use super::super::untouched::edits;
use super::*;
use crate::app::library::print::{Destination, Pages};
use crate::app::library::{collage, growing, merge, prints, slideshow, stitch, video};

const PHOTOS: [&str; 2] = ["a.png", "b.png"];
const VIEWS: [&str; 2] = ["left.png", "right.png"];

/// A wall of blocks of all shades, as a camera sees it that far along.
fn wall(folder: &Path, name: &str, from: u32) {
    let shade = |x: u32, y: u32, side: u32| {
        let mixed = (x / side).wrapping_mul(73_856_093) ^ (y / side).wrapping_mul(19_349_663);
        mixed % 97
    };
    let picture = RgbImage::from_fn(480, 320, |x, y| {
        let level = u8::try_from(40 + shade(x + from, y, 8) + shade(x + from, y, 32)).unwrap_or(0);
        Rgb([level, level, 255 - level])
    });
    picture.save(folder.join(name)).expect("photo");
}

/// Two dark prints on a scanner's white lid.
fn scan(folder: &Path) {
    let on = |x: u32, y: u32| {
        [(60, 50), (420, 300)]
            .iter()
            .any(|&(left, top)| (left..left + 260).contains(&x) && (top..top + 180).contains(&y))
    };
    let scan = RgbImage::from_fn(760, 540, |x, y| Rgb([if on(x, y) { 40 } else { 235 }; 3]));
    scan.save(folder.join("scan.png")).expect("scan");
}

/// A clip and a tune, when this machine has ffmpeg to make them.
pub(super) fn clip_and_tune(folder: &Path) -> bool {
    let make = |source: &str, name: &str| {
        let arguments = ["-f", "lavfi", "-i", source];
        sin_fixtures::filmed(&arguments, &folder.join(name)).expect("filmed")
    };
    make("testsrc=duration=2:size=64x48:rate=10", "clip.mp4")
        && make("sine=frequency=440:duration=1", "tune.wav")
}

fn content(root: &Path, name: &str) -> ContentHash {
    sin_engine::hash_of(&std::fs::read(root.join(name)).expect("read"))
}

fn items(root: &Path) -> Vec<SheetItem> {
    let item = |name: &str| {
        let (rotation, develop) = edits();
        SheetItem { relative: name.into(), content: content(root, name), rotation, develop }
    };
    PHOTOS.map(item).into()
}

fn sources(root: &Path, names: &[&str]) -> Vec<Source> {
    let xmp = sin_catalog::xmp::write(None, &captioned());
    let source = |name: &&str| {
        let (relative, xmp) = (name.into(), Some(xmp.clone()));
        let origin = Origin { relative, xmp, ..Origin::default() };
        Source { content: content(root, name), rotation: Rotation::quarter_turns(2), origin }
    };
    names.iter().map(source).collect()
}

fn captioned() -> Meta {
    Meta { caption: Some("Tide & sand".into()), ..Meta::default() }
}

/// Copies in every format, some with words and a mark.
pub(super) fn exports(root: &Path, folder: &Path) -> Vec<Cmd> {
    let mark = Watermark { text: "\u{a9} Ada".into(), corner: Corner::TopLeft };
    let formats = [
        (Format::Jpeg { quality: 77 }, Some(20), Some(mark)),
        (Format::Png, None, None),
        (Format::WebP, Some(16), None),
        (Format::Avif { quality: 60 }, None, None),
        (Format::Tiff, None, None),
    ];
    let export = |(format, longest_side, watermark): (Format, Option<u32>, _)| {
        let (rotation, develop) = edits();
        let xmp = (longest_side.is_some()).then(|| sin_catalog::xmp::write(None, &captioned()));
        let file_name = format!("copy.{}", Format::extension(format, Path::new("a.png")));
        let relative = PHOTOS[0].into();
        let items = vec![ExportItem { relative, rotation, develop, file_name, xmp }];
        let options = ExportOptions {
            folder: folder.into(),
            longest_side,
            format,
            watermark,
            effort: sin_output::export::Effort::default(),
        };
        Cmd::Export { root: root.into(), items, options }
    };
    formats.map(export).into()
}

/// A sheet, pages and a collage.
pub(super) fn pages(root: &Path, folder: &Path) -> Vec<Cmd> {
    let (at, items) = (root.to_path_buf(), items(root));
    let options = sin_output::print::PrintOptions::default();
    let to = Destination::Folder(folder.into());
    let pages = Pages { root: at.clone(), items: items.clone(), options, to };
    let options = CollageOptions::default();
    vec![
        Cmd::Sheet { root: at.clone(), items: items.clone(), folder: folder.into(), again: None },
        Cmd::Print(pages),
        Cmd::Collage(collage::Making { root: at, items, options }),
    ]
}

/// A merge, a panorama and split prints.
pub(super) fn joined_and_split(root: &Path, _: &Path) -> Vec<Cmd> {
    let at = root.to_path_buf();
    let merging = merge::Merging { root: at.clone(), items: sources(root, &PHOTOS) };
    let stitching = stitch::Stitching { root: at.clone(), items: sources(root, &VIEWS) };
    let scans = sources(root, &["scan.png"]);
    vec![
        Cmd::Merge(merging),
        Cmd::Stitch(stitching),
        Cmd::Split(prints::Splitting { root: at, items: scans, print: None }),
    ]
}

const SIZE: Size = Size::ALL[1];

/// A slideshow with music, short as each of its frames is drawn, and a
/// trimmed clip.
pub(super) fn slideshow_and_trim(root: &Path) -> Vec<Cmd> {
    let (at, music) = (root.to_path_buf(), Some(root.join("tune.wav")));
    let options = SlideshowOptions { size: SIZE, seconds: 1, music, ..Default::default() };
    let items = items(root).split_off(1);
    let (path, content) = ("clip.mp4".into(), content(root, "clip.mp4"));
    let (span, cut) = ((0.25, 1.5), Cut::Exact);
    vec![
        Cmd::Slideshow(slideshow::Showing { root: at.clone(), items, options }),
        Cmd::Trim(video::Trimming { root: at, path, content, span, cut }),
    ]
}

/// A video of someone growing up.
pub(super) fn growing_up(root: &Path) -> Vec<Cmd> {
    let face = Area::from_fractions(0.5, 0.4, 0.3, 0.4).expect("a face");
    let grown = |item| Grown { item, face, when: "May 2024".into() };
    let photos = items(root).into_iter().map(grown).collect();
    let options = GrowOptions { size: SIZE, pace: Pace::ALL[0], ..GrowOptions::default() };
    let (root, person) = (root.to_path_buf(), "Ana".into());
    vec![Cmd::Grow(Box::new(growing::Making { root, person, photos, options, music: None }))]
}

/// Puts the originals in the folder and names those that were made.
pub(super) fn originals(root: &Path) -> Vec<&'static str> {
    for name in PHOTOS {
        photo(root, name);
    }
    wall(root, VIEWS[0], 0);
    wall(root, VIEWS[1], 180);
    scan(root);
    [&PHOTOS[..], &VIEWS, &["scan.png"]].concat()
}
