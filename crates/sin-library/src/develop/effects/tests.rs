use image::{Rgba, RgbaImage};
use sin_catalog::develop::{Effect, Spot};

use super::*;
use crate::develop::{narrowed, on_bytes, widened};

fn with(effects: &[Effect]) -> Develop {
    let mut develop = Develop::default();
    for effect in effects {
        effect.apply(&mut develop.effects);
    }
    develop
}

fn applied(pixels: &RgbaImage, effects: &[Effect]) -> RgbaImage {
    let mut pixels = pixels.clone();
    on_bytes(&mut pixels, |pixels| apply(pixels, &with(effects)));
    pixels
}

fn flat(level: [u8; 3]) -> RgbaImage {
    RgbaImage::from_pixel(80, 60, Rgba([level[0], level[1], level[2], 255]))
}

fn red(pixels: &RgbaImage, x: u32, y: u32) -> u8 {
    pixels.get_pixel(x, y).0[0]
}

#[test]
fn vignettes_darken_or_lighten_the_corners_only() {
    let grey = flat([128; 3]);
    let dark = applied(&grey, &[Effect::Vignette(-100)]);
    assert!(red(&dark, 0, 0) < 60 && red(&dark, 40, 30) == 128);
    let light = applied(&grey, &[Effect::Vignette(60)]);
    assert!(red(&light, 79, 59) > 180 && red(&light, 40, 30) == 128);
    assert_eq!(dark.get_pixel(0, 0).0[3], 255, "alpha is kept");
}

#[test]
fn filters_and_tints_change_colour() {
    let mut sky = flat([60, 90, 200]);
    sky.put_pixel(0, 0, Rgba([200, 60, 50, 255]));
    let red_filter = applied(&sky, &[Effect::Filter(Some(0))]);
    let [r, g, b, _] = red_filter.get_pixel(5, 5).0;
    assert!(r == g && g == b, "black and white");
    assert!(red(&red_filter, 0, 0) > r, "red things come out lighter than blue ones");
    let blue_filter = applied(&sky, &[Effect::Filter(Some(240))]);
    assert!(red(&blue_filter, 0, 0) < red(&blue_filter, 5, 5));
    let washed = applied(&flat([128; 3]), &[Effect::Tint(Tint::new(30, 100))]);
    let [r, g, b, _] = washed.get_pixel(5, 5).0;
    assert!(r > g && g > b, "grey takes the orange");
    let ends = applied(&flat([0; 3]), &[Effect::Tint(Tint::new(30, 100))]);
    assert_eq!(ends.get_pixel(5, 5).0, [0, 0, 0, 255], "black stays black");
}

#[test]
fn focal_black_and_white_keeps_colour_in_the_circle() {
    let colour = flat([200, 50, 50]);
    let spot = Spot::new(0.25, 0.5, 0.2);
    let focal = applied(&colour, &[Effect::Focal(spot)]);
    assert_eq!(focal.get_pixel(20, 30).0, [200, 50, 50, 255], "colour in the middle");
    let [r, g, b, _] = focal.get_pixel(78, 30).0;
    assert!(r == g && g == b, "grey far away");
}

#[test]
fn glow_lightens_and_soft_focus_blurs_the_edges() {
    let mut stripes =
        RgbaImage::from_fn(200, 150, |x, _| Rgba([if x % 8 < 4 { 40 } else { 220 }; 4]));
    let glowing = applied(&stripes, &[Effect::Glow(100)]);
    let sum = |p: &RgbaImage| p.pixels().map(|p| u64::from(p.0[0])).sum::<u64>();
    assert!(sum(&glowing) > sum(&stripes));
    stripes.put_pixel(0, 0, Rgba([40; 4]));
    let soft = applied(&stripes, &[Effect::SoftFocus(100)]);
    assert_eq!(soft.get_pixel(100, 75), stripes.get_pixel(100, 75), "sharp in the middle");
    let edge = (0..8).map(|x| red(&soft, x, 2));
    let (low, high) = edge.fold((255, 0), |(lo, hi), v| (lo.min(v), hi.max(v)));
    assert!(high - low < 60, "the stripes melt at the edge: {low}..{high}");
}

#[test]
fn grain_is_the_same_each_time_and_keeps_the_light() {
    let grey = flat([128; 3]);
    let mut once = grey.clone();
    on_bytes(&mut once, |pixels| grain(pixels, 60));
    let mut twice = grey.clone();
    on_bytes(&mut twice, |pixels| grain(pixels, 60));
    assert_eq!(once, twice);
    assert_ne!(once, grey);
    let mean = once.pixels().map(|p| f64::from(p.0[0])).sum::<f64>() / f64::from(80 * 60);
    assert!((mean - 128.0).abs() < 3.0, "mean {mean}");
    let mut none = grey.clone();
    on_bytes(&mut none, |pixels| grain(pixels, 0));
    assert_eq!(none, grey);
}

#[test]
fn nothing_happens_without_effects() {
    let grey = flat([90; 3]);
    assert_eq!(applied(&grey, &[]), grey);
    let mut empty = Deep::new(0, 4);
    apply(&mut empty, &with(&[Effect::Glow(50)]));
    assert_eq!(empty.dimensions(), (0, 4));
    let tiny = Spot::new(0.5, 0.5, 0.0001);
    let look = Look::new(&with(&[Effect::Focal(tiny)]).effects, Some([1.0, 1.0, 0.0]), (2.0, 2.0));
    assert!(look.is_plain(), "a circle of no size does nothing");
}

#[test]
fn wide_blurs_are_made_small_and_read_back_smoothly() {
    let mut pixels = RgbaImage::from_pixel(5, 3, Rgba([100, 100, 100, 255]));
    pixels.put_pixel(4, 2, Rgba([200, 0, 50, 255]));
    let small = narrowed(&shrunk(&widened(&pixels), 2.0));
    assert_eq!(small.dimensions(), (3, 2));
    assert_eq!(
        (small.get_pixel(0, 0).0, small.get_pixel(2, 1).0),
        ([100, 100, 100, 255], [200, 0, 50, 255])
    );
    let even = RgbaImage::from_pixel(120, 90, Rgba([70, 80, 90, 255]));
    let blur = Blur::new(&widened(&even), 12.0);
    let middle = blur.at(60.0, 45.0).map(u8::of);
    assert_eq!((blur.small.dimensions(), middle), ((30, 23), [70, 80, 90, 255]));
}
