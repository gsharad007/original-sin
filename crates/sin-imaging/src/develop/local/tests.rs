use image::{DynamicImage, Rgba, RgbaImage};
use sin_catalog::develop::{Point, Spot};

use super::*;
use crate::develop::developed;

fn with(locals: &[Local]) -> Develop {
    Develop { local: locals.to_vec(), ..Develop::default() }
}

fn applied(locals: &[Local]) -> RgbaImage {
    on(&RgbaImage::from_pixel(100, 80, Rgba([100, 100, 100, 255])), locals)
}

fn on(pixels: &RgbaImage, locals: &[Local]) -> RgbaImage {
    developed(&DynamicImage::ImageRgba8(pixels.clone()), &with(locals), None)
}

fn level(pixels: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    pixels.get_pixel(x, y).0
}

#[test]
fn radial_adjustments_work_inside_or_outside_their_circle() {
    let spot = Spot::new(0.5, 0.5, 0.25).expect("spot");
    let lit = applied(&[Local::new(Area::Radial { spot, outside: false })]);
    assert!(level(&lit, 50, 40)[0] > 110, "the middle is lighter");
    assert_eq!(level(&lit, 2, 2), [100, 100, 100, 255], "far away stays");
    let framed = Local { exposure: -50, ..Local::new(Area::Radial { spot, outside: true }) };
    let framed = applied(&[framed]);
    assert!(level(&framed, 2, 2)[0] < 80 && level(&framed, 50, 40)[0] == 100);
}

#[test]
fn graduated_adjustments_fade_from_one_end_to_the_other() {
    let (from, to) = (Point::new(0.5, 0.0).expect("from"), Point::new(0.5, 0.5).expect("to"));
    let sky = applied(&[Local::new(Area::Graduated { from, to })]);
    let column: Vec<u8> = (0..80).map(|y| level(&sky, 50, y)[0]).collect();
    assert!(column[0] < 80, "full at the start: {}", column[0]);
    assert!(column.windows(2).all(|w| w[0] <= w[1]), "fading down the photo");
    assert_eq!(column[60], 100, "nothing past the end");
}

#[test]
fn saturation_and_warmth_change_colour() {
    let spot = Spot::new(0.5, 0.5, 1.0).expect("spot");
    let warm =
        Local { exposure: 0, warmth: 50, ..Local::new(Area::Radial { spot, outside: false }) };
    let [r, g, b, _] = level(&applied(&[warm]), 50, 40);
    assert!(r > g && g > b, "warmer");
    let colour = RgbaImage::from_pixel(10, 10, Rgba([200, 80, 80, 255]));
    let grey = Local { exposure: 0, saturation: -100, ..warm };
    let colour = on(&colour, &[Local { warmth: 0, ..grey }]);
    let [r, g, b, _] = colour.get_pixel(5, 5).0;
    assert!(r == g && g == b, "no colour left");
    assert_eq!(applied(&[]), RgbaImage::from_pixel(100, 80, Rgba([100, 100, 100, 255])));
}
