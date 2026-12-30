use image::{DynamicImage, Rgb, RgbImage};
use sin_cast::NearestFrom as _;
use sin_catalog::develop::{Crop, Optics};

use super::source::{curve, reach};
use super::*;

const CAMERA: (u32, u32) = (4000, 3000);

#[test]
fn places_evened_out_over_a_square_are_where_the_mapping_puts_them() {
    let bent = Optics { distortion: 100, vertical: 100, horizontal: -100, ..Optics::default() };
    let recipe = Develop { straighten: 150, optics: bent, ..Develop::default() };
    let corners = [((0, 0), (40, 20)), ((3701, 2703), (299, 297)), ((1999, 1501), (17, 33))];
    for (corner, size) in corners {
        even((&recipe, CAMERA), Part { corner, size });
    }
    even((&recipe, (256, 192)), Part::all((256, 192)));
    even((&recipe, (30, 40)), Part::all((30, 40)));
}

/// That every place of a part of the picture `recipe` makes is within a few
/// hundredths of a pixel of where the mapping puts it.
fn even((recipe, camera): (&Develop, (u32, u32)), part: Part) {
    let turned = Shape::new(recipe, (camera, camera), None).turned.expect("turned");
    let (width, height) = (f64::from(camera.0), f64::from(camera.1));
    let at = |x: f64, y: f64| <[f64; 2]>::from(turned.mapping.source((x / width, y / height)));
    let corner = |(x, y)| at(f64::from(x), f64::from(y));
    let (places, mut row) = (Places::new((part, square(camera)), corner), Vec::new());
    for y in part.corner.1..part.corner.1 + part.size.1 {
        places.along(y, &mut row);
        assert!(row.len() >= usize::saturating_from(part.size.0));
        for (place, x) in row.iter().zip(part.corner.0..part.corner.0 + part.size.0) {
            let exact = at(f64::from(x) + 0.5, f64::from(y) + 0.5);
            let off = (place[0] - exact[0]).hypot(place[1] - exact[1]);
            assert!(off < 0.06, "{off} off at {x}, {y} of {camera:?}");
        }
    }
}

#[test]
fn a_smaller_picture_is_worked_out_in_smaller_squares() {
    let squares = [(4000, 3000), (9000, 100), (192, 256), (30, 40), (1, 1)].map(square);
    assert_eq!(squares, [15, 16, 4, 1, 1]);
}

#[test]
fn as_much_is_read_as_the_points_need_and_two_pixels_round_it() {
    assert_eq!(reach([12.5, 30.75, 20.0].into_iter(), 99.0), (10, 24));
    assert_eq!(reach([-7.0, 120.0].into_iter(), 99.0), (-2, 105), "no further than the picture");
}

#[test]
fn a_curve_passes_through_the_pixels_and_keeps_the_light() {
    assert_eq!(curve(0.0), [0.0, 1.0, 0.0, 0.0]);
    for step in 0..=16 {
        let t = f32::nearest_from(step) / 16.0;
        let weights = curve(t);
        assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-6, "all of the light at {t}");
        let line = weights.iter().zip([-1.0, 0.0, 1.0, 2.0]).map(|(weight, at)| weight * at);
        assert!((line.sum::<f32>() - t).abs() < 1e-6, "a slope is read as it is at {t}");
    }
}

#[test]
fn a_picture_only_cropped_is_read_pixel_for_pixel() {
    let crop = Crop::new(0.1003, 0.2, 0.7, 0.9001);
    let shape = Shape::new(&Develop { crop, ..Develop::default() }, (CAMERA, CAMERA), None);
    assert!(shape.turned.is_none());
    assert_eq!((shape.corner, shape.size), ((401, 600), (2399, 2100)));
    let lens = Optics { vignetting: 20, ..Optics::default() };
    let lit = Develop { crop, optics: lens, ..Develop::default() };
    assert!(Shape::new(&lit, (CAMERA, CAMERA), None).turned.is_some(), "but not through a lens");
}

#[test]
fn a_photo_turned_a_little_stays_as_sharp_as_it_was() {
    let level = |x: u32, y: u32| if (x / 3 + y / 3).is_multiple_of(2) { 60 } else { 190 };
    let photo = RgbImage::from_fn(400, 300, |x, y| Rgb([level(x, y); 3]));
    let photo = DynamicImage::ImageRgb8(photo);
    let recipe = Develop { straighten: 10, ..Develop::default() };
    let made = crate::develop::developed(&photo, &recipe, None);
    let spread = |levels: Vec<f64>| {
        let count = f64::from(u32::saturating_from(levels.len()));
        let mean = levels.iter().sum::<f64>() / count;
        (levels.iter().map(|level| (level - mean).powi(2)).sum::<f64>() / count).sqrt()
    };
    let before = spread(photo.to_rgb8().pixels().map(|pixel| f64::from(pixel.0[0])).collect());
    let after = spread(made.pixels().map(|pixel| f64::from(pixel.0[0])).collect());
    assert!(after > before * 0.8, "{after} of {before}");
}
