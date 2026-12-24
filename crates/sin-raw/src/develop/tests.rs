use super::*;
use crate::filter::Pattern;
use crate::filter::tests::XTRANS;
use crate::scene::BAYER;
use crate::sensor::{Layout, Sensor};

fn srgb_from_xyz() -> [[f64; 3]; 3] {
    invert(XYZ_FROM_SRGB).expect("invertible")
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_camera_that_sees_in_srgb_needs_no_turning() {
    let colour = Colour::new(srgb_from_xyz(), [0.5, 1.0, 0.8], 0.5).expect("a colour");
    for (row, expected) in
        colour.to_srgb.iter().zip([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
    {
        assert!(row.iter().zip(expected).all(|(&a, b)| close(a, b)), "{row:?}");
    }
    assert!(
        colour.balance.iter().zip([2.0, 1.0, 1.25]).all(|(&a, b)| close(a, b)),
        "{:?}",
        colour.balance
    );
    assert_eq!(colour.tone, tone_table(0.5));
    let bright = Colour::new(srgb_from_xyz(), [1.0; 3], 9.0).expect("a colour");
    assert_eq!(bright.tone, tone_table(4.0), "brightening stops at four stops");
}

#[test]
fn colours_that_cannot_be_turned_are_refused() {
    let flat = multiply([[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], srgb_from_xyz());
    assert_eq!(Colour::new([[0.0; 3]; 3], [1.0; 3], 0.0), None);
    assert_eq!(Colour::new(flat, [1.0; 3], 0.0), None);
    assert_eq!(Colour::new(srgb_from_xyz(), [1.0, 0.0, 1.0], 0.0), None);
    assert_eq!(Colour::new(srgb_from_xyz(), [1.0, f64::NAN, 1.0], 0.0), None);
}

#[test]
fn a_matrix_times_its_inverse_is_the_identity() {
    let m = [[2.0, -1.0, 0.5], [0.3, 1.5, -0.2], [0.1, 0.4, 3.0]];
    let product = multiply(m, invert(m).expect("invertible"));
    for (i, row) in product.iter().enumerate() {
        for (j, &v) in row.iter().enumerate() {
            assert!((v - f64::from(u8::from(i == j))).abs() < 1e-12);
        }
    }
}

/// A sensor seeing one colour everywhere through the filter `pattern`.
fn seeing(colour: [f32; 3], pattern: Pattern, (width, height): (usize, usize)) -> Sensor {
    let light =
        (0..width * height).map(|at| colour[pattern.colour(at % width, at / width)]).collect();
    Sensor { width, height, layout: Layout::Filtered(pattern), light }
}

fn pixels(planes: &Planes) -> Vec<[f32; 3]> {
    planes.rgb.as_chunks::<3>().0.to_vec()
}

#[test]
fn every_filter_pattern_gives_back_the_colour_seen() {
    let bayer = [[[0, 1], [1, 2]], [[2, 1], [1, 0]], [[1, 0], [2, 1]], [[1, 2], [0, 1]]];
    let patterns = bayer.map(|colours| (Pattern::Bayer(colours), (3, 2)));
    for (pattern, small) in patterns.into_iter().chain([(Pattern::XTrans(XTRANS), (2, 1))]) {
        let sensor = seeing([0.2, 0.5, 0.4], pattern, (6, 4));
        let whole = demosaic(sensor.clone(), [1.5, 1.0, 2.0], false);
        assert_eq!((whole.width, whole.height), (6, 4));
        let half = demosaic(sensor, [1.5, 1.0, 2.0], true);
        assert_eq!((half.width, half.height), small);
        for pixel in pixels(&whole).into_iter().chain(pixels(&half)) {
            assert!(
                pixel.iter().zip([0.3, 0.5, 0.8]).all(|(&a, b)| close(a, b)),
                "{pattern:?} {pixel:?}"
            );
        }
    }
}

#[test]
fn light_past_full_is_clipped_before_it_is_spread() {
    let sensor = seeing([0.8, 0.9, 0.1], BAYER, (4, 4));
    let planes = demosaic(sensor, [2.0, 1.0, 1.0], false);
    assert!(pixels(&planes).iter().all(|pixel| close(pixel[0], 1.0) && close(pixel[1], 0.9)));
}

#[test]
fn a_smooth_ramp_is_filled_in_exactly_inside_the_edges() {
    let (width, height) = (8, 8);
    let small = |v: usize| f32::from(u8::try_from(v).expect("small"));
    let ramp = |x: usize, y: usize| 0.02f32.mul_add(small(y), 0.01f32.mul_add(small(x), 0.1));
    let light = (0..width * height).map(|at| ramp(at % width, at / width)).collect();
    let sensor =
        Sensor { width, height, layout: Layout::Filtered(Pattern::Bayer([[1, 0], [2, 1]])), light };
    let planes = demosaic(sensor, [1.0; 3], false);
    for y in 2..height - 2 {
        for x in 2..width - 2 {
            let at = (y * width + x) * 3;
            assert!(planes.rgb[at..at + 3].iter().all(|&v| close(v, ramp(x, y))), "({x}, {y})");
        }
    }
}

#[test]
fn a_linear_raw_is_balanced_and_clipped() {
    let sensor = Sensor {
        width: 2,
        height: 1,
        layout: Layout::Linear,
        light: vec![0.25, 0.5, 0.9, 0.1, 0.2, 0.3],
    };
    let planes = demosaic(sensor, [2.0, 1.0, 1.5], true);
    assert_eq!((planes.width, planes.height), (2, 1));
    let expected = [0.5, 0.5, 1.0, 0.2, 0.2, 0.45];
    assert!(planes.rgb.iter().zip(expected).all(|(&a, b)| close(a, b)), "{:?}", planes.rgb);
}

#[test]
fn rendering_runs_from_black_to_white_and_brightens_with_exposure() {
    let same = Colour {
        balance: [1.0; 3],
        to_srgb: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        tone: tone_table(0.0),
    };
    let planes =
        Planes { width: 3, height: 1, rgb: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.18, 0.18, 0.18] };
    let picture = rendered(&planes, &same).expect("a picture");
    assert_eq!(&picture.as_raw()[..6], &[0, 0, 0, 65_535, 65_535, 65_535]);
    let grey = picture.as_raw()[6];
    assert!((100 * 257..140 * 257).contains(&grey), "{grey}");
    let brighter = rendered(&planes, &Colour { tone: tone_table(1.0), ..same }).expect("a picture");
    assert!(brighter.as_raw()[6] > grey);
    assert!(rendered(&Planes { width: 2, height: 2, rgb: vec![0.0; 3] }, &same).is_none());
    let table = tone_table(0.0);
    assert!(table.windows(2).all(|pair| pair[0] <= pair[1]));
    let shadows: std::collections::BTreeSet<u16> = table[..256].iter().copied().collect();
    assert!(shadows.len() > 200, "the darkest steps stay apart: {}", shadows.len());
}
