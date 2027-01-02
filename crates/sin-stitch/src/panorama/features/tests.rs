use image::Rgb;

use super::*;

fn near(found: f32, expected: f32) -> bool {
    (found - expected).abs() < 1e-5
}

/// Light with no pattern to it.
fn speckled(width: u32, height: u32) -> Deep {
    let mut state = 7_u32;
    let mut level = || {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        u16::saturating_from(state >> 16)
    };
    Deep::from_fn(width, height, |_, _| Rgb([level(), level(), level()]))
}

#[test]
fn a_photos_grey_weighs_its_colours_and_lies_between_its_pixels() {
    const FULL: u16 = u16::MAX;
    let mut colours = [[0; 3]; 9];
    colours[..4].copy_from_slice(&[[FULL, 0, 0], [0, FULL, 0], [0, 0, FULL], [FULL; 3]]);
    colours[5] = [FULL; 3];
    let picture = Deep::from_fn(3, 3, |x, y| Rgb(colours[usize::saturating_from(y * 3 + x)]));
    let light = Light::of(&picture);
    let expected = [0.2126, 0.7152, 0.0722, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    for (at, expected) in (0_u32..).zip(expected) {
        let found = light.at((f64::from(at % 3), f64::from(at / 3)));
        assert!(near(found, expected), "{found}, not {expected}");
    }
    // WHY: a quarter along the first row is 0.33825, along the second 0.75 and the third nought
    let between = [(0.25, 0.5), (0.25, 1.5), (2.4, 1.0)].map(|at| light.at(at));
    let expected = [0.544_125, 0.375, 1.0];
    assert!(between.iter().zip(expected).all(|(&a, b)| near(a, b)), "{between:?}");
}

#[test]
fn a_photo_is_drawn_on_the_cylinder_about_its_middle() {
    let picture = speckled(40, 31);
    let lens = Lens::new(picture.dimensions(), Some(20.0));
    let (sheet, light) = (sheet(&picture, lens), Light::of(&picture));
    let (width, height) = (sheet.grey.width, sheet.grey.height);
    assert!((30..40).contains(&width), "{width} across");
    assert_eq!(height, 31);
    let corner = (f64::from(width - 1) / -2.0, -15.0);
    assert_eq!(sheet.corner, corner);
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
        let pixel = lens.back((f64::from(x) + corner.0, f64::from(y) + corner.1));
        let expected = if lens.holds(pixel) { light.at(pixel) } else { 0.0 };
        assert!(near(sheet.grey.at(x.into(), y.into()), expected), "at {x} {y}");
        let at = usize::saturating_from(y * width + x);
        assert_eq!(sheet.inside[at], lens.holds(pixel), "at {x} {y}");
    }
    let is_partly_empty = sheet.inside.contains(&false) && sheet.inside.contains(&true);
    assert!(is_partly_empty, "its corners fall outside the photo");
}

#[test]
fn corners_are_weighed_as_pixel_by_pixel() {
    let light = Light::of(&speckled(19, 13));
    let values = light.values.iter().map(|&value| narrow(value)).collect();
    let grey = Plane { width: 19, height: 13, values };
    let places: Vec<_> = (0..13).flat_map(|y| (0..19).map(move |x| (x, y))).collect();
    let summed = |pick: fn(f32, f32) -> f32| {
        let product = |&(x, y): &(i64, i64)| {
            let across = (grey.at(x + 1, y) - grey.at(x - 1, y)) / 2.0;
            pick(across, (grey.at(x, y + 1) - grey.at(x, y - 1)) / 2.0)
        };
        let values = places.iter().map(product).collect();
        Plane { width: 19, height: 13, values }.blurred().blurred()
    };
    let (xx, yy, xy) = (summed(|a, _| a * a), summed(|_, d| d * d), summed(|a, d| a * d));
    let found = strength(&grey);
    for (at, &(x, y)) in places.iter().enumerate() {
        let (xx, yy, xy) = (xx.values[at], yy.values[at], xy.values[at]);
        let (determinant, trace) = (xx.mul_add(yy, -xy * xy), xx + yy);
        let expected = (HARRIS * trace).mul_add(-trace, determinant);
        assert!((found.values[at] - expected).abs() < 1e-7, "at {x} {y}");
    }
}
