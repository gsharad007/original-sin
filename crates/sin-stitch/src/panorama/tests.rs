use std::path::PathBuf;

use exif::{Field, In, Tag, Value};
use image::{DynamicImage, ImageFormat, Rgb};

use super::exposure::encoded;
use super::fit::Similarity;
use super::*;
use sin_cast::SaturatingFrom;
use sin_output::made::Origin;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

/// Where a camera points, how far it leans, and how much light it lets in.
#[derive(Clone, Copy, Debug)]
struct View {
    /// Degrees to the right.
    yaw: f64,
    /// Degrees up.
    pitch: f64,
    /// Degrees clockwise.
    roll: f64,
    gain: f64,
}

const fn turned(yaw: f64) -> View {
    View { yaw, pitch: 0.0, roll: 0.0, gain: 1.0 }
}

/// The focal length the stitching assumes of photos that do not say.
fn focal() -> f64 {
    lens::ASSUMED / 43.266_615 * f64::from(WIDTH).hypot(f64::from(HEIGHT))
}

/// The light seen in each direction, its angle across and down, from 0 to
/// 1: blocks of a degree, each a shade of its own, over broader blocks of
/// four.
fn world(across: f64, down: f64) -> [f64; 3] {
    let block = |size: f64, seed: i64| {
        let (x, y) = (whole(across.to_degrees() / size), whole(down.to_degrees() / size));
        f64::from(
            u32::try_from(((x * 73_856_093) ^ (y * 19_349_663) ^ seed).rem_euclid(1000))
                .expect("small"),
        ) / 999.0
    };
    let level = 0.3f64.mul_add(block(1.0, 0), 0.5f64.mul_add(block(4.0, 7), 0.15));
    [level, 0.9f64.mul_add(level, 0.05), 0.8f64.mul_add(-level, 1.0)]
}

fn whole(value: f64) -> i64 {
    i64::saturating_from(value.floor())
}

/// What the camera sees through the point `(x, y)` from its middle.
fn seen(view: View, (x, y): (f64, f64)) -> [f64; 3] {
    let (lean, tilt, turn) =
        (view.roll.to_radians(), view.pitch.to_radians(), view.yaw.to_radians());
    let (x, y) = (x.mul_add(lean.cos(), -y * lean.sin()), x.mul_add(lean.sin(), y * lean.cos()));
    let (y, z) =
        (y.mul_add(tilt.cos(), -focal() * tilt.sin()), y.mul_add(tilt.sin(), focal() * tilt.cos()));
    let (x, z) = (x.mul_add(turn.cos(), z * turn.sin()), z.mul_add(turn.cos(), -x * turn.sin()));
    world(x.atan2(z), y.atan2(x.hypot(z)))
}

/// The photo the camera takes, four rays to a pixel.
fn photo(view: View) -> Deep {
    let middle = (f64::from(WIDTH - 1) / 2.0, f64::from(HEIGHT - 1) / 2.0);
    Deep::from_fn(WIDTH, HEIGHT, |x, y| {
        let rays = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)];
        let mut light = [0.0; 3];
        for (dx, dy) in rays {
            let colour = seen(view, (f64::from(x) - middle.0 + dx, f64::from(y) - middle.1 + dy));
            light.iter_mut().zip(colour).for_each(|(sum, value)| *sum += value / 4.0);
        }
        Rgb(light.map(|value| encoded(value * view.gain)))
    })
}

fn looks(views: &[View]) -> Vec<Look> {
    views
        .iter()
        .map(|&view| Look { small: photo(view), full: (WIDTH, HEIGHT), full_frame: None })
        .collect()
}

fn source(relative: PathBuf) -> Source {
    let content = sin_engine::hash_of(relative.as_os_str().as_encoded_bytes());
    let origin = Origin { relative, ..Origin::default() };
    Source { content, rotation: Rotation::default(), origin }
}

/// The photos saved as 16-bit PNGs in a library of their own.
fn library(views: &[View]) -> (tempfile::TempDir, Vec<Source>) {
    let root = tempfile::tempdir().expect("tempdir");
    let sources = (0..).zip(views).map(|(at, &view)| {
        let relative = PathBuf::from(format!("pan-{at}.png"));
        let picture = DynamicImage::ImageRgb16(photo(view));
        picture.save_with_format(root.path().join(&relative), ImageFormat::Png).expect("png");
        source(relative)
    });
    let sources = sources.collect();
    (root, sources)
}

fn arranged_from(views: &[View], turned: bool) -> Result<Arrangement, String> {
    let sources = vec![source(PathBuf::new()); views.len()];
    let cancel = Cancel::default();
    let run = Run { root: Path::new(""), sources: &sources, cancel: &cancel, report: &|_| {} };
    arrangement(&run, &looks(views), turned)
}

#[test]
fn photos_turned_from_one_spot_are_placed_by_how_far_they_turned() {
    let arrangement =
        arranged_from(&[turned(-35.0), turned(0.0), turned(35.0)], false).expect("arranged");
    assert_eq!(arrangement.anchor, 1, "the middle photo overlaps most");
    let slide = focal() * 35_f64.to_radians();
    for (laid, side) in arrangement.laid.iter().zip([-1.0_f64, 0.0, 1.0]) {
        let place = laid.place;
        assert!((side.mul_add(-slide, place.x)).abs() < 1.0, "{place:?} against {}", side * slide);
        assert!(place.y.abs() < 1.0 && place.angle().abs() < 0.003, "{place:?}");
        assert!((place.scale() - 1.0).abs() < 0.005, "{place:?}");
    }
}

#[test]
fn the_panorama_is_drawn_as_the_photo_in_the_middle_sees_it() {
    let views = [turned(-60.0), turned(-30.0), turned(0.0), turned(30.0), turned(60.0)];
    let arrangement = arranged_from(&views, false).expect("arranged");
    assert_eq!(arrangement.anchor, 2);
    let place = arrangement.laid[2].place;
    assert!(place.x.abs() < 1e-9 && place.y.abs() < 1e-9 && place.angle().abs() < 1e-9);
}

#[test]
fn a_leaning_photo_is_turned_upright() {
    let views = [turned(-30.0), turned(0.0), View { roll: 3.0, ..turned(30.0) }];
    let arrangement = arranged_from(&views, false).expect("arranged");
    let lean = arrangement.laid[2].place.angle().to_degrees();
    assert!((lean - 3.0).abs() < 0.3, "{lean}");
}

/// How far the panorama is from the world, on average, from 0 to 1, with
/// the world moved `by` pixels across.
fn error(picture: &Deep, plan: &Plan, by: f64) -> f64 {
    let rays = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)];
    let mut total = 0.0;
    for (x, y, pixel) in picture.enumerate_pixels() {
        let (u, v) = (
            (f64::from(x) + 0.5) / plan.scale - 0.5 + plan.area.left + by,
            (f64::from(y) + 0.5) / plan.scale - 0.5 + plan.area.top,
        );
        let mut truth = [0.0; 3];
        for (du, dv) in rays {
            let colour = world((u + du) / focal(), ((v + dv) / focal()).atan());
            truth.iter_mut().zip(colour).for_each(|(sum, value)| *sum += value / 4.0);
        }
        let truth = truth.map(|light| f64::from(encoded(light)) / 65535.0);
        let made = pixel.0.map(|sample| f64::from(sample) / 65535.0);
        total +=
            made.iter().zip(truth).map(|(made, truth)| (made - truth).abs()).sum::<f64>() / 3.0;
    }
    total / f64::from(picture.width() * picture.height())
}

/// The panorama drawn from the photos in a library, with its plan.
fn drawn(views: &[View]) -> (Deep, Plan) {
    let (root, sources) = library(views);
    let cancel = Cancel::default();
    let run = Run { root: root.path(), sources: &sources, cancel: &cancel, report: &|_| {} };
    let arrangement = arranged(&run, &look(&run).expect("looked")).expect("arranged");
    let plan = plan(&arrangement).expect("planned");
    (draw(&run, &arrangement, &plan).expect("drawn"), plan)
}

#[test]
fn the_panorama_shows_the_world_as_the_middle_photo_sees_it_turning() {
    let (picture, plan) = drawn(&[turned(35.0), turned(-35.0), turned(0.0)]);
    assert_eq!(picture.dimensions(), plan.size);
    let (width, height) = picture.dimensions();
    assert!(width > 750 && height > 280, "{width} \u{d7} {height}");
    let (lined, off) = (error(&picture, &plan, 0.0), error(&picture, &plan, 1.0));
    assert!(lined < 0.01 && lined < off / 2.0, "{lined} against {off} a pixel off");
}

#[test]
fn photos_taken_darker_are_brightened_to_match() {
    let views = [turned(-35.0), turned(0.0), View { gain: 0.6, ..turned(35.0) }];
    let arrangement = arranged_from(&views, false).expect("arranged");
    let plan = plan(&arrangement).expect("planned");
    for (gains, wanted) in plan.gains.iter().zip([1.0, 1.0, 1.0 / 0.6]) {
        assert!(gains.iter().all(|gain| (gain / wanted - 1.0).abs() < 0.03), "{gains:?}");
    }
}

#[test]
fn photos_taken_tilting_up_make_a_tall_panorama() {
    let views =
        [View { pitch: -30.0, ..turned(0.0) }, turned(0.0), View { pitch: 30.0, ..turned(0.0) }];
    let (root, sources) = library(&views);
    let stitched = stitch(root.path(), &sources, &Cancel::default(), &|_| {}).expect("stitched");
    let (width, height) = stitched.picture.dimensions();
    assert!(height > width && height > 600, "{width} \u{d7} {height}");
    assert_eq!(stitched.reference, 1);
}

#[test]
fn a_panorama_says_which_photos_it_was_made_of() {
    let sources = ["a.jpg", "b.jpg"].map(|name| source(name.into()));
    let made = Stitched { picture: Deep::new(1, 1), reference: 1 }.making(&sources);
    assert_eq!((made.what.as_str(), made.value("Reference")), (WHAT, Some(2)));
    assert_eq!(made.originals, [sources[0].original(), sources[1].original()]);
}

#[test]
fn what_cannot_be_stitched_says_why() {
    let (root, mut sources) = library(&[turned(0.0), turned(30.0), turned(170.0)]);
    let run = |sources: &[Source], cancel: &Cancel| {
        stitch(root.path(), sources, cancel, &|_| {}).expect_err("refused")
    };
    assert_eq!(run(&sources[..1], &Cancel::default()), "Choose two or more photos to stitch.");
    assert_eq!(
        run(&sources, &Cancel::default()),
        "pan-2.png does not overlap the others enough to be stitched."
    );
    let stopped = Cancel::default();
    stopped.request();
    assert_eq!(run(&sources[..2], &stopped), "Stopped stitching the panorama.");
    sources[1].origin.relative = "missing.png".into();
    assert_eq!(run(&sources[..2], &Cancel::default()), "missing.png could not be read.");
}

#[test]
fn progress_is_told_in_order_and_the_middle_photo_is_the_reference() {
    let (root, sources) = library(&[turned(-30.0), turned(0.0), turned(30.0)]);
    let steps = std::sync::Mutex::new(Vec::new());
    let report = |step| steps.lock().expect("steps").push(step);
    let stitched = stitch(root.path(), &sources, &Cancel::default(), &report).expect("stitched");
    assert_eq!(stitched.reference, 1);
    assert_eq!(steps.into_inner().expect("steps"), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn similarities_undo_and_follow_each_other() {
    let map = Similarity { a: 0.98, b: 0.05, x: 12.0, y: -3.0 };
    let (u, v) = map.then(map.inverse()).apply((40.0, -7.0));
    assert!((u - 40.0).abs() < 1e-9 && (v + 7.0).abs() < 1e-9);
    let twice = map.then(map).apply((1.0, 2.0));
    let stepwise = map.apply(map.apply((1.0, 2.0)));
    assert!((twice.0 - stepwise.0).abs() < 1e-9 && (twice.1 - stepwise.1).abs() < 1e-9);
}

#[test]
fn the_largest_covered_rectangle_is_kept() {
    let grid = ["..####....", ".######...", "#######.##", ".######...", "...###...."];
    let at = |value: u32| usize::try_from(value).expect("small");
    let covers = |x: u32, y: u32| grid[at(y)].as_bytes()[at(x)] == b'#';
    assert_eq!(crop::largest(10, 5, covers), Some((1, 1, 6, 3)));
    assert_eq!(crop::largest(3, 2, |_, _| false), None);
}

/// A TIFF holding only these EXIF fields.
fn exif(fields: &[(Tag, Value)]) -> Vec<u8> {
    let make = Field {
        tag: Tag::Make,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![b"Canon".to_vec()]),
    };
    let fields: Vec<Field> = (fields.iter())
        .map(|(tag, value)| Field { tag: *tag, ifd_num: In::PRIMARY, value: value.clone() })
        .chain([make])
        .collect();
    let mut writer = exif::experimental::Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    writer.write(&mut bytes, true).expect("written");
    bytes.into_inner()
}

#[test]
fn the_focal_length_comes_from_the_exif_or_the_size_of_the_sensor() {
    let rational = |num, denom| Value::Rational(vec![exif::Rational { num, denom }]);
    let said = exif(&[(Tag::FocalLengthIn35mmFilm, Value::Short(vec![35]))]);
    assert_eq!(lens::full_frame(&said, (3888, 2592)), Some(35.0));
    let canon = [
        (Tag::FocalLength, rational(25, 1)),
        (Tag::FocalPlaneXResolution, rational(3_888_000, 876)),
        (Tag::FocalPlaneYResolution, rational(2_592_000, 584)),
        (Tag::FocalPlaneResolutionUnit, Value::Short(vec![2])),
    ];
    let worked_out = lens::full_frame(&exif(&canon), (3888, 2592)).expect("worked out");
    assert!((worked_out - 40.4).abs() < 0.2, "{worked_out}");
    assert_eq!(lens::full_frame(&exif(&canon[..1]), (3888, 2592)), None, "no sensor size");
    assert_eq!(lens::full_frame(b"not a photo", (3888, 2592)), None);
}
