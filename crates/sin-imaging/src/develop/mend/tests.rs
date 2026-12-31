use image::{DynamicImage, Rgba, RgbaImage};
use sin_catalog::develop::{Develop, Point, Spot};

use super::*;
use crate::develop::developed;

fn spot(x: f64, y: f64, radius: f64) -> Spot {
    Spot::new(x, y, radius).expect("spot")
}

fn mended(pixels: &RgbaImage, patch: Patch) -> RgbaImage {
    let recipe = Develop { patches: vec![patch], ..Develop::default() };
    developed(&DynamicImage::ImageRgba8(pixels.clone()), &recipe, None)
}

#[test]
fn a_clone_copies_the_part_chosen_and_nothing_else() {
    let halves = RgbaImage::from_fn(200, 100, |x, _| {
        Rgba(if x < 100 { [200, 40, 40, 255] } else { [40, 40, 200, 255] })
    });
    let from = Point::new(0.75, 0.5).expect("point");
    let cloned = mended(&halves, Patch::copy(spot(0.25, 0.5, 0.2), from));
    assert_eq!(cloned.get_pixel(50, 50).0, [40, 40, 200, 255], "blue in the middle");
    assert_eq!(cloned.get_pixel(50, 5).0, [200, 40, 40, 255], "red outside the spot");
    let rim = cloned.get_pixel(50, 31).0[2];
    assert!(rim > 40 && rim < 200, "the rim fades: {rim}");
}

#[test]
fn healing_hides_a_blemish_on_a_gradient() {
    let mut skin = RgbaImage::from_fn(200, 200, |x, _| {
        let level = u8::try_from(80 + x / 2).unwrap_or(u8::MAX);
        Rgba([level, level, level, 255])
    });
    for y in 96..104 {
        for x in 96..104 {
            skin.put_pixel(x, y, Rgba([20, 20, 20, 255]));
        }
    }
    let healed = mended(&skin, Patch::heal(spot(0.5, 0.5, 0.04)));
    let middle = healed.get_pixel(100, 100).0[0];
    assert!(middle.abs_diff(130) <= 6, "the blemish is gone: {middle}");
    assert_eq!(healed.get_pixel(10, 10), skin.get_pixel(10, 10), "far away stays");
}

#[test]
fn the_source_found_avoids_busy_parts() {
    let mut plain = RgbaImage::from_pixel(200, 200, Rgba([120, 120, 120, 255]));
    for y in 0..200 {
        for x in 115..155 {
            let stripe = if (x + y) % 4 < 2 { 0 } else { 255 };
            plain.put_pixel(x, y, Rgba([stripe, stripe, stripe, 255]));
        }
    }
    plain.put_pixel(100, 100, Rgba([0, 0, 0, 255]));
    let source =
        best_source(&DynamicImage::ImageRgba8(plain.clone()).into_rgba16(), (100.5, 100.5), 8.0);
    assert!(source.0 + 8.0 < 115.0 || source.0 - 8.0 > 155.0, "{source:?}");
    let healed = mended(&plain, Patch::heal(spot(0.5025, 0.5025, 0.04)));
    assert_eq!(healed.get_pixel(100, 100).0, [120, 120, 120, 255]);
}

#[test]
fn tiny_spots_and_edges_are_safe() {
    let grey = RgbaImage::from_pixel(50, 40, Rgba([90, 90, 90, 255]));
    assert_eq!(mended(&grey, Patch::heal(spot(0.5, 0.5, 0.01))), grey, "under a pixel");
    let corner = mended(&grey, Patch::heal(spot(0.0, 0.0, 0.3)));
    assert_eq!(corner.get_pixel(0, 0).0, [90, 90, 90, 255]);
    let far = Point::new(1.0, 1.0).expect("point");
    let edge = mended(&grey, Patch::copy(spot(0.02, 0.98, 0.2), far));
    assert_eq!(edge.get_pixel(1, 38).0, [90, 90, 90, 255]);
}
