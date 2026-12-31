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

/// Every pixel of a picture, row by row.
pub(super) fn pixels(planes: &Planes) -> Vec<[f32; 3]> {
    let row = |y: usize| {
        let mut row = [(); 3].map(|()| vec![0.0; planes.width]);
        (planes.fill)(y, &mut row);
        (0..planes.width).map(move |x| row.each_ref().map(|colour| colour[x]))
    };
    (0..planes.height).flat_map(row).collect()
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
    let pixels = pixels(&planes);
    for y in 2..height - 2 {
        for x in 2..width - 2 {
            assert!(pixels[y * width + x].iter().all(|&v| close(v, ramp(x, y))), "({x}, {y})");
        }
    }
}

/// A sensor whose readings have no pattern to them.
fn speckled(pattern: Pattern, (width, height): (usize, usize)) -> Sensor {
    let mut state = 7_u32;
    let mut next = |_| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        f32::nearest_from(state >> 8) / 16_777_216.0
    };
    let light = (0..width * height).map(&mut next).collect();
    Sensor { width, height, layout: Layout::Filtered(pattern), light }
}

#[test]
fn a_small_picture_averages_each_block_of_the_filter() {
    for (pattern, block, across) in [(BAYER, 2, 7), (Pattern::XTrans(XTRANS), 3, 5)] {
        let sensor = speckled(pattern, (across * block + 1, 4 * block));
        let (width, light) = (sensor.width, sensor.light.clone());
        let small = demosaic(sensor, [1.0; 3], true);
        assert_eq!((small.width, small.height), (across, 4));
        for (at, pixel) in pixels(&small).into_iter().enumerate() {
            let places = (0..block * block).map(|cell| (cell % block, cell / block));
            let places = places.map(|(x, y)| (at % across * block + x, at / across * block + y));
            let mean = |colour| {
                let own = places.clone().filter(|&(x, y)| pattern.colour(x, y) == colour);
                let seen: Vec<f32> = own.map(|(x, y)| light[y * width + x]).collect();
                seen.iter().sum::<f32>() / f32::nearest_from(seen.len())
            };
            let is_near = pixel.iter().zip([0, 1, 2].map(mean)).all(|(&a, b)| close(a, b));
            assert!(is_near, "{pattern:?} at {at}");
        }
    }
}

#[test]
fn many_pixels_at_once_come_out_as_one_by_one() {
    // WHY: a row this long is worked in lanes, and each of these four columns one by one
    let whole = speckled(BAYER, (39, 7));
    let made = pixels(&demosaic(whole.clone(), [1.1, 1.0, 1.3], false));
    for left in [0, 6, 14, 20, 28] {
        let rows = whole.light.chunks(39).flat_map(|row| row[left..left + 11].to_vec());
        let part = Sensor { width: 11, light: rows.collect(), ..whole.clone() };
        let part = pixels(&demosaic(part, [1.1, 1.0, 1.3], false));
        for (x, y) in (2..9).flat_map(|x| (0..7).map(move |y| (x, y))) {
            assert_eq!(made[y * 39 + left + x], part[y * 11 + x], "{x} {y} from {left}");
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
    let (made, expected) = (pixels(&planes), [[0.5, 0.5, 1.0], [0.2, 0.2, 0.45]]);
    let made = made.as_flattened().iter().zip(expected.as_flattened());
    assert!(made.into_iter().all(|(&a, &b)| close(a, b)));
}

#[test]
fn rendering_runs_from_black_to_white_and_brightens_with_exposure() {
    let same = Colour {
        balance: [1.0; 3],
        to_srgb: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        tone: tone_table(0.0),
    };
    let greys = |_, row: &mut Row| row.fill(vec![0.0, 1.0, 0.18]);
    let planes = Planes { width: 3, height: 1, fill: Box::new(greys) };
    let picture = rendered(&planes, &same).expect("a picture");
    assert_eq!(&picture.as_raw()[..6], &[0, 0, 0, 65_535, 65_535, 65_535]);
    let grey = picture.as_raw()[6];
    assert!((100 * 257..140 * 257).contains(&grey), "{grey}");
    let brighter = rendered(&planes, &Colour { tone: tone_table(1.0), ..same }).expect("a picture");
    assert!(brighter.as_raw()[6] > grey);
    let table = tone_table(0.0);
    assert!(table.windows(2).all(|pair| pair[0] <= pair[1]));
    let shadows: std::collections::BTreeSet<u16> = table[..256].iter().copied().collect();
    assert!(shadows.len() > 200, "the darkest steps stay apart: {}", shadows.len());
}
