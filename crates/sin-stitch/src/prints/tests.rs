use std::f64::consts::PI;
use std::path::PathBuf;

use sin_catalog::Rotation;

use image::Rgb;

use super::*;
use sin_output::made::Origin;

/// The scanner's lid: a little off white, with a little noise.
const LID: u16 = 60_000;
/// The four quarters of a print, so which way up it came out shows.
const QUARTERS: [[u16; 3]; 4] = [
    [52_000, 9_000, 9_000],
    [9_000, 46_000, 9_000],
    [9_000, 9_000, 50_000],
    [50_000, 48_000, 8_000],
];
const GREY: [u16; 3] = [38_000; 3];

/// A print to lay on a scan: where, how big, leaning how far in degrees,
/// and whether its top third is as white as the lid, with only its edge
/// to show where it ends.
#[derive(Clone, Copy)]
struct Laid {
    centre: (f64, f64),
    size: (f64, f64),
    degrees: f64,
    white_sky: bool,
}

const fn laid(centre: (f64, f64), size: (f64, f64), degrees: f64) -> Laid {
    Laid { centre, size, degrees, white_sky: false }
}

/// Where a point of the scan falls on the print, as shares of its width
/// and height, if it falls on it.
fn on(laid: &Laid, (x, y): (f64, f64)) -> Option<(f64, f64)> {
    let (sin, cos) = laid.degrees.to_radians().sin_cos();
    let (dx, dy) = (x - laid.centre.0, y - laid.centre.1);
    let (across, down) = (dx.mul_add(cos, dy * sin), dy.mul_add(cos, -(dx * sin)));
    let (u, v) = (across / laid.size.0 + 0.5, down / laid.size.1 + 0.5);
    ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then_some((u, v))
}

/// The print's colour at a share of its width and height.
fn colour(laid: &Laid, (u, v): (f64, f64)) -> [u16; 3] {
    let edge = 6.0 / laid.size.0.min(laid.size.1);
    if laid.white_sky && (u < edge || v < edge || u > 1.0 - edge || v > 1.0 - edge) {
        return GREY;
    }
    if laid.white_sky && v < 1.0 / 3.0 {
        return [LID + 1_500; 3];
    }
    QUARTERS[usize::from(u >= 0.5) + 2 * usize::from(v >= 0.5)]
}

/// A scan of `width` by `height` with the prints laid on it.
fn scan((width, height): (u32, u32), prints: &[Laid]) -> Deep {
    Deep::from_fn(width, height, |x, y| {
        let point = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let found = prints.iter().find_map(|laid| on(laid, point).map(|at| colour(laid, at)));
        let noise = u16::try_from((x * 7 + y * 13) % 5).unwrap_or(0) * 80;
        Rgb(found.unwrap_or([LID + noise; 3]))
    })
}

/// The print found matches the one laid, to within the pixels the scan
/// is looked at in.
fn matches(found: &Print, laid: &Laid, factor: f64) {
    let near = |a: f64, b: f64, by: f64| assert!((a - b).abs() <= by, "{found:?}: {a} vs {b}");
    near(found.centre.0, laid.centre.0, 2.0 * factor);
    near(found.centre.1, laid.centre.1, 2.0 * factor);
    near(found.size.0, laid.size.0, 4.0 * factor);
    near(found.size.1, laid.size.1, 4.0 * factor);
    near(found.angle, laid.degrees.to_radians(), 0.6_f64.to_radians());
}

const THREE: [Laid; 3] = [
    laid((330.0, 300.0), (420.0, 300.0), 0.0),
    laid((1_150.0, 330.0), (360.0, 480.0), 8.0),
    Laid { centre: (750.0, 880.0), size: (520.0, 380.0), degrees: -15.0, white_sky: true },
];

#[test]
fn prints_at_any_slant_are_found_in_reading_order() {
    let found = find(&scan((1_600, 1_200), &THREE));
    assert_eq!(found.len(), 3, "{found:?}");
    for (found, laid) in found.iter().zip(&THREE) {
        matches(found, laid, 2.0);
    }
    assert_eq!(found[0].angle, 0.0, "a level print is cut on whole pixels");
}

#[test]
fn a_print_comes_out_level_and_the_right_way_up() {
    let slanted = laid((600.0, 450.0), (500.0, 360.0), 12.0);
    let scan = scan((1_200, 900), &[slanted]);
    let [print] = find(&scan)[..] else { panic!("one print") };
    let cut = cut(&scan, &print);
    let (width, height) = (f64::from(cut.width()), f64::from(cut.height()));
    assert!((width - 500.0).abs() <= 8.0 && (height - 360.0).abs() <= 8.0, "{width}x{height}");
    for (quarter, (u, v)) in
        [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().enumerate()
    {
        let at = cut.get_pixel(floored(width * u), floored(height * v)).0;
        let off = at.iter().zip(QUARTERS[quarter]).map(|(&a, b)| a.abs_diff(b)).max();
        assert!(off < Some(600), "quarter {quarter}: {at:?}");
    }
    for (x, y) in [(1.0, height / 4.0), (width / 4.0, 1.0), (width - 2.0, height * 0.75)] {
        let edge = cut.get_pixel(floored(x), floored(y)).0;
        assert!(edge.iter().any(|&c| c < 20_000), "no lid at the edge: {edge:?}");
    }
}

#[test]
fn a_print_in_a_corner_and_one_on_its_side_are_found() {
    let corner = laid((250.0, 200.0), (500.0, 400.0), 0.0);
    let on_side = laid((900.0, 600.0), (300.0, 420.0), 80.0);
    let found = find(&scan((1_200, 900), &[corner, on_side]));
    assert_eq!(found.len(), 2, "{found:?}");
    matches(&found[0], &corner, 2.0);
    let turned = Laid { size: (420.0, 300.0), degrees: -10.0, ..on_side };
    matches(&found[1], &turned, 2.0);
}

#[test]
fn a_blank_scan_with_dust_and_the_lid_s_shadow_has_no_prints() {
    let mut blank = scan((1_200, 900), &[]);
    for (x, y) in [(100, 100), (700, 300), (705, 310), (300, 800)] {
        for (dx, dy) in (0..5).flat_map(|dx| (0..5).map(move |dy| (dx, dy))) {
            blank.put_pixel(x + dx, y + dy, Rgb([4_000; 3]));
        }
    }
    for (x, y) in (1_190..1_200).flat_map(|x| (0..900).map(move |y| (x, y))) {
        blank.put_pixel(x, y, Rgb([9_000; 3]));
    }
    assert_eq!(find(&blank), []);
    assert_eq!(find(&Deep::new(4, 4)), [], "too small to look at");
}

#[test]
fn the_smallest_rectangle_lies_along_a_side_of_the_hull() {
    let square = hull(vec![(0, 0), (4, 0), (4, 4), (0, 4), (2, 2), (1, 3)]);
    assert_eq!(square.len(), 4);
    let diamond = smallest(&hull(vec![(5, 0), (10, 5), (5, 10), (0, 5)])).expect("a rectangle");
    assert!((diamond.angle.abs() - PI / 4.0).abs() < 1e-9, "{diamond:?}");
    assert!(diamond.size.0.mul_add(diamond.size.1, -50.0).abs() < 1e-9);
    let (x, y) = diamond.centre;
    assert!((x - 5.0).abs() < 1e-9 && (y - 5.0).abs() < 1e-9, "{diamond:?}");
}

#[test]
fn each_print_is_saved_beside_the_scan_keeping_what_it_says() {
    let root = tempfile::tempdir().expect("root");
    let two =
        [laid((300.0, 260.0), (400.0, 300.0), 5.0), laid((850.0, 600.0), (380.0, 420.0), 0.0)];
    image::DynamicImage::ImageRgb16(scan((1_200, 900), &two))
        .save(root.path().join("scan.png"))
        .expect("saved");
    let origin = Origin { relative: "scan.png".into(), ..Origin::default() };
    let content = sin_engine::hash_of(b"the scan");
    let source = Source { content, rotation: Rotation::default(), origin };
    let saved = split(root.path(), &source).expect("split");
    let paths: Vec<PathBuf> = saved.iter().map(|facts| facts.path.clone()).collect();
    assert_eq!(paths, [PathBuf::from("scan (print 1).jpg"), PathBuf::from("scan (print 2).jpg")]);
    let shape = saved[1].shape.map(|shape| (shape.width(), shape.height()));
    let (width, height) = shape.expect("a size");
    assert!(width.abs_diff(380) <= 8 && height.abs_diff(420) <= 8, "{width}x{height}");
    let first = std::fs::read(root.path().join("scan (print 1).jpg")).expect("read");
    assert!(image::load_from_memory(&first).is_ok());
    let making = sin_catalog::xmp::making_in(&first).expect("how it was made");
    assert_eq!((making.what.as_str(), making.originals), ("print 1", vec![source.original()]));
    let angle = making.settings.iter().find(|(name, _)| name == "Angle").map(|(_, angle)| angle);
    let angle: f64 = angle.and_then(|angle| angle.parse().ok()).expect("an angle");
    assert!((angle.abs().to_degrees() - 5.0).abs() < 0.5, "{angle}");
    let missing =
        Source { origin: Origin { relative: "gone.png".into(), ..Origin::default() }, ..source };
    assert_eq!(split(root.path(), &missing).err().as_deref(), Some("gone.png could not be read."));
}

#[test]
fn prints_are_found_on_a_scan_saved_as_a_jpeg() {
    let mut bytes = Vec::new();
    let eight = image::DynamicImage::ImageRgb16(scan((1_600, 1_200), &THREE)).into_rgb8();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
        .encode_image(&eight)
        .expect("encoded");
    let read = image::load_from_memory(&bytes).expect("decoded").into_rgb16();
    let found = find(&read);
    assert_eq!(found.len(), 3, "{found:?}");
    for (found, laid) in found.iter().zip(&THREE) {
        matches(found, laid, 2.0);
    }
}
