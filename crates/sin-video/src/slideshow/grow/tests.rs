use std::fs;

use image::{Rgba, RgbaImage, imageops};
use sin_catalog::develop::Crop;
use sin_catalog::{Develop, Rotation};
use sin_core::ContentHash;

use super::*;
use crate::play::probe;

/// The bytes of one of the test photos, or `None` when `SIN_TEST_PHOTOS` is
/// not set.
fn test_photo(name: &str) -> Option<Vec<u8>> {
    Some(fs::read(sin_fixtures::photo(name)?).expect("test photo"))
}

const STEADY: Pace = Pace::ALL[1];

fn nothing(_: usize) {}

fn item(relative: &str, rotation: Rotation, develop: Develop) -> SheetItem {
    let content = ContentHash::from_bytes([relative.len().try_into().unwrap_or(0); 32]);
    SheetItem { relative: relative.into(), content, rotation, develop }
}

#[test]
fn the_first_photo_holds_a_second_and_the_last_two() {
    assert_eq!(slides(0, STEADY), Vec::<usize>::new());
    assert_eq!(slides(1, STEADY), [0, 0, 0]);
    assert_eq!(slides(3, STEADY), [0, 0, 0, 1, 2, 2, 2, 2, 2]);
    assert_eq!(steps(3, Pace::ALL[2]), 2 + 1 + 3);
    assert!((STEADY.seconds() - 0.4).abs() < 1e-9);
}

#[test]
fn eyes_too_close_or_leaning_too_far_are_not_trusted() {
    let level = Pose::eyes([100.0, 200.0], [160.0, 200.0]).expect("level");
    assert_eq!((level.between, level.apart, level.lean), ((130.0, 200.0), 60.0, 0.0));
    let leaning = Pose::eyes([100.0, 200.0], [160.0, 260.0]).expect("leaning");
    assert!((leaning.lean - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    assert_eq!(Pose::eyes([100.0, 200.0], [100.0, 260.0]), None, "on its side");
    assert_eq!(Pose::eyes([100.0, 200.0], [100.5, 200.0]), None, "too close");
    let boxed = Pose::boxed([200.0, 300.0, 100.0, 120.0]);
    assert_eq!((boxed.between, boxed.apart, boxed.lean), ((200.0, 285.6), 47.0, 0.0));
}

/// A grey photo with two white dots for eyes, sized to how far apart
/// they are.
fn dotted(size: (u32, u32), eyes: [(f64, f64); 2]) -> RgbaImage {
    let mut photo = RgbaImage::from_pixel(size.0, size.1, Rgba([90, 90, 90, 255]));
    let radius = (eyes[1].0 - eyes[0].0).hypot(eyes[1].1 - eyes[0].1) / 6.0;
    for (x, y) in eyes {
        for (px, py, pixel) in photo.enumerate_pixels_mut() {
            if (f64::from(px) - x).hypot(f64::from(py) - y) <= radius {
                *pixel = Rgba([255, 255, 255, 255]);
            }
        }
    }
    photo
}

/// The middle of the white pixels on each half of a frame.
fn dots(frame: &RgbaImage) -> [(f64, f64); 2] {
    let half = frame.width() / 2;
    [0, 1].map(|side| {
        let white =
            frame.enumerate_pixels().filter(|(x, _, p)| (*x >= half) == (side == 1) && p[0] > 200);
        let (count, sx, sy) = white.fold((0.0, 0.0, 0.0), |(n, sx, sy), (x, y, _)| {
            (n + 1.0, sx + f64::from(x), sy + f64::from(y))
        });
        (sx / count, sy / count)
    })
}

#[test]
fn eyes_anywhere_on_a_photo_come_out_level_in_the_same_place_and_size() {
    let frame = (200, 200);
    let wanted = EYES_APART * 200.0;
    let sides = (EYES_AT.0.mul_add(200.0, -wanted / 2.0), EYES_AT.0.mul_add(200.0, wanted / 2.0));
    let photos = [
        ((640, 480), [(100.0, 100.0), (180.0, 100.0)]),
        ((300, 500), [(200.0, 400.0), (230.0, 410.0)]),
        ((800, 800), [(400.0, 300.0), (600.0, 250.0)]),
    ];
    for (size, eyes) in photos {
        let photo = dotted(size, eyes);
        let [right, left] = eyes.map(<[f64; 2]>::from);
        let pose = Pose::eyes(right, left).expect("eyes");
        let out = aligned(&photo, pose, frame);
        let [(ax, ay), (bx, by)] = dots(&out);
        let at = EYES_AT.1 * 200.0;
        for (got, want) in [(ax, sides.0), (ay, at), (bx, sides.1), (by, at)] {
            assert!((got - want).abs() < 2.0, "{size:?}: {got} for {want}");
        }
    }
}

#[test]
fn the_marked_face_follows_the_photos_crop_and_turn() {
    let face = Area::from_fractions(0.25, 0.5, 0.1, 0.2).expect("area");
    let photo = RgbaImage::new(400, 200);
    let plain = placed(face, (&Develop::default(), 0), &photo).expect("plain");
    assert_eq!(plain.map(f64::round), [100.0, 100.0, 40.0, 40.0]);
    let upright = RgbaImage::new(200, 400);
    let turned = placed(face, (&Develop::default(), 1), &upright).expect("turned");
    assert_eq!(turned.map(f64::round), [100.0, 100.0, 40.0, 40.0]);
    let crop = Crop::new(0.0, 0.0, 0.5, 1.0).expect("crop");
    let cropped = Develop { crop: Some(crop), ..Develop::default() };
    let half = RgbaImage::new(200, 200);
    let kept = placed(face, (&cropped, 0), &half).expect("kept");
    assert_eq!(kept.map(f64::round), [100.0, 100.0, 40.0, 40.0]);
    let away = Area::from_fractions(0.75, 0.5, 0.1, 0.2).expect("area");
    assert_eq!(placed(away, (&cropped, 0), &half), None, "cropped away");
}

#[test]
fn names_are_made_safe_for_files() {
    assert_eq!(file_safe("Ana"), "Ana");
    assert_eq!(file_safe("A/B: \"C\""), "A B   C");
    assert_eq!(file_safe(" ..? "), "Someone");
}

/// The portrait, at `scale`, on a grey canvas at `at`, saved as `name`;
/// with its face's box as the library marks it.
fn portrait_on(root: &Path, portrait: &RgbaImage, name: &str, (scale, at): Placing) -> Area {
    let (w, h) = (sized(portrait.width(), scale), sized(portrait.height(), scale));
    let portrait = imageops::resize(portrait, w, h, imageops::FilterType::Triangle);
    let mut canvas = RgbaImage::from_pixel(1200, 900, Rgba([120, 120, 120, 255]));
    imageops::overlay(&mut canvas, &portrait, at.0, at.1);
    canvas.save(root.join(name)).expect("save");
    let rgb = DynamicImage::ImageRgba8(canvas).into_rgb8();
    let found = Detector::new().expect("detector").find(&rgb).expect("found");
    let [x, y, fw, fh] = found.first().expect("a face").rect.map(f64::from);
    let (across, down) = (fw.mul_add(0.5, x) / 1200.0, fh.mul_add(0.5, y) / 900.0);
    Area::from_fractions(across, down, fw / 1200.0, fh / 900.0).expect("area")
}

/// How large a portrait is drawn on its photo, and where.
type Placing = (f64, (i64, i64));

/// Three photos of the portrait, at different sizes and places.
const PLACES: [(&str, Placing); 3] =
    [("a.png", (1.0, (40, 60))), ("b.png", (2.2, (300, 20))), ("c.png", (0.8, (800, 500)))];

/// The photos of a test portrait in `root`, each with its face marked, or
/// `None` without the test photos.
fn portraits(root: &Path) -> Option<Vec<Grown>> {
    let portrait = test_photo("portrait-a.jpg")?;
    let portrait = image::load_from_memory(&portrait).expect("portrait").into_rgba8();
    let grown = |(name, place)| {
        let face = portrait_on(root, &portrait, name, place);
        let item = item(name, Rotation::default(), Develop::default());
        Grown { item, face, when: "May 2024".into() }
    };
    Some(PLACES.into_iter().map(grown).collect())
}

/// Where the detector finds the eyes on a card.
fn eyes_on(card: &Card, detector: &Detector) -> Pose {
    let frame = RgbaImage::from_fn(card.width, card.height, |x, y| {
        let at = 3 * (usize::try_from(y * card.width + x).unwrap_or(0));
        Rgba([card.pixels[at], card.pixels[at + 1], card.pixels[at + 2], 255])
    });
    let found = detector.find(&DynamicImage::ImageRgba8(frame).into_rgb8()).expect("found");
    let face = found.first().expect("the face in the frame");
    Pose::eyes(face.marks[0].map(f64::from), face.marks[1].map(f64::from)).expect("eyes")
}

#[test]
fn the_same_face_small_or_large_anywhere_comes_out_in_one_place() {
    let folder = tempfile::tempdir().expect("folder");
    let detector = Detector::new().expect("detector");
    let size = Size { name: "Small", width: 320, height: 320 };
    let options = GrowOptions { size, dates: false, ..GrowOptions::default() };
    let wanted = EYES_APART * 320.0;
    let Some(portraits) = portraits(folder.path()) else { return };
    for grown in portraits {
        let card = drawn(folder.path(), &grown, &options, Some(&detector)).expect("drawn");
        let pose = eyes_on(&card, &detector);
        let (x, y) = pose.between;
        let off = EYES_AT.0.mul_add(-320.0, x).hypot(EYES_AT.1.mul_add(-320.0, y));
        assert!(off < 6.0, "{pose:?}");
        assert!((pose.apart - wanted).abs() < wanted * 0.1 && pose.lean.abs() < 0.08, "{pose:?}");
    }
}

#[test]
fn a_growing_up_video_holds_the_first_and_last_faces_and_is_named_for_them() {
    let folder = tempfile::tempdir().expect("folder");
    if ffmpeg().is_none() {
        return;
    }
    let root = folder.path();
    let Some(photos) = portraits(root) else { return };
    let size = Size { name: "Small", width: 160, height: 160 };
    let options = GrowOptions { size, ..GrowOptions::default() };
    let made = make((root, "Ana"), &photos, (&options, None), &Cancel::default(), &nothing);
    let made = made.expect("made");
    assert_eq!(made, root.join("Slideshows/Ana growing up.mp4"));
    let clip = probe(&made).expect("a video");
    let seconds = 0.4 * f64::from(u32::try_from(steps(3, STEADY)).unwrap_or(0));
    assert!((clip.duration - seconds).abs() < 0.2 && clip.width == 160, "{clip:?} for {seconds}");
    let said = crate::slideshow::tests::said_by(&made);
    assert_eq!(said, options.making(&photos.iter().collect::<Vec<_>>()));
    assert_eq!(said.originals[0].settings[1], ("When".to_owned(), "May 2024".to_owned()));
    let back: Vec<_> = said.originals.iter().zip(&photos).collect();
    for (said, grown) in back {
        assert_eq!(Grown::from_original(grown.item.clone(), said).as_ref(), Some(grown));
    }
    let gone = Grown {
        item: item("gone.png", Rotation::default(), Develop::default()),
        ..photos[0].clone()
    };
    let with_gone = [vec![gone], photos.clone()].concat();
    let other = make((root, "Bo"), &with_gone, (&options, None), &Cancel::default(), &nothing);
    let read = |video: &Path| fs::read(video).expect("read");
    assert!(read(&other.expect("made")) == read(&made), "as without the one that is gone");
    let stopped = Cancel::default();
    stopped.request();
    let none = make((root, "Ana"), &photos, (&options, None), &stopped, &nothing);
    assert_eq!(none, Err("Stopped making the video.".to_owned()));
    assert_eq!(fs::read_dir(root.join("Slideshows")).expect("list").count(), 2);
}

#[test]
fn a_faces_box_puts_its_eyes_near_where_the_detector_finds_them() {
    let detector = Detector::new().expect("detector");
    for name in ["portrait-a.jpg", "portrait-b.jpg", "astronaut.jpg"] {
        let Some(bytes) = test_photo(name) else { return };
        let picture = image::load_from_memory(&bytes).expect("picture").into_rgb8();
        for face in detector.find(&picture).expect("found") {
            let [x, y, w, h] = face.rect.map(f64::from);
            let boxed = Pose::boxed([x + w / 2.0, y + h / 2.0, w, h]);
            let eyes = Pose::eyes(face.marks[0].map(f64::from), face.marks[1].map(f64::from))
                .expect("eyes");
            let off = (boxed.between.0 - eyes.between.0).hypot(boxed.between.1 - eyes.between.1);
            assert!(off < 0.1 * w && (boxed.apart / eyes.apart - 1.0).abs() < 0.1, "{name}");
        }
    }
}

#[test]
fn every_choice_reads_back_and_so_does_whose_video_it_is() {
    for (pace, size) in Pace::ALL.into_iter().zip(Size::ALL) {
        let options = GrowOptions { size, pace, blend: pace == STEADY, dates: pace != STEADY };
        assert_eq!(GrowOptions::from_making(&options.making(&[])), Some(options));
    }
    assert_eq!(GrowOptions::from_making(&Making::new(WHAT, Vec::new())), None);
    let whose = |name: &str| whose(&Path::new("Slideshows").join(name));
    assert_eq!(whose("Ana Lim growing up (2).mp4"), "Ana Lim");
    assert_eq!(whose("birthday.mp4"), "birthday");
    let item = item("a.png", Rotation::default(), Develop::default());
    let said = |face: &str| item.original().with("Face", &face);
    for face in ["0.5 0.5 0.1", "0.5 0.5 0.1 x", "0.5 0.5 0.1 7"] {
        assert_eq!(Grown::from_original(item.clone(), &said(face)), None, "{face}");
    }
}
