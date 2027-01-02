use image::{DynamicImage, Rgba, RgbaImage};
use sin_catalog::develop::{Develop, Effect, Spot, Tint};

use super::looks::{Filter, Vignette, Wash};
use super::*;
use crate::develop::developed;
use crate::develop::tile::Part;

fn with(effects: &[Effect]) -> Develop {
    let mut develop = Develop::default();
    for effect in effects {
        effect.apply(&mut develop.effects);
    }
    develop
}

fn applied(pixels: &RgbaImage, effects: &[Effect]) -> RgbaImage {
    developed(&DynamicImage::ImageRgba8(pixels.clone()), &with(effects), None)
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
    let [near, beyond] = [33, 36].map(|x| focal.get_pixel(x, 30).0);
    assert!(near[0] > near[1] && near[0] < 200, "it fades from inside the rim: {near:?}");
    assert!(beyond[0] == beyond[1], "and ends a little outside: {beyond:?}");
}

#[test]
fn glow_lightens_and_soft_focus_blurs_the_edges() {
    let stripes = RgbaImage::from_fn(200, 150, |x, _| Rgba([if x % 8 < 4 { 40 } else { 220 }; 4]));
    let glowing = applied(&stripes, &[Effect::Glow(100)]);
    let sum = |p: &RgbaImage| p.pixels().map(|p| u64::from(p.0[0])).sum::<u64>();
    assert!(sum(&glowing) > sum(&stripes));
    let soft = applied(&stripes, &[Effect::SoftFocus(100)]);
    assert_eq!(soft.get_pixel(100, 75), stripes.get_pixel(100, 75), "sharp in the middle");
    let edge = (8..16).map(|x| red(&soft, x, 2));
    let (low, high) = edge.fold((255, 0), |(lo, hi), v| (lo.min(v), hi.max(v)));
    assert!(high - low < 60, "the stripes melt at the edge: {low}..{high}");
}

#[test]
fn grain_is_the_same_each_time_and_keeps_the_light() {
    let grey = flat([128; 3]);
    let once = applied(&grey, &[Effect::Grain(60)]);
    assert_eq!(once, applied(&grey, &[Effect::Grain(60)]));
    assert_ne!(once, grey);
    let mean = once.pixels().map(|p| f64::from(p.0[0])).sum::<f64>() / f64::from(80 * 60);
    assert!((mean - 128.0).abs() < 3.0, "mean {mean}");
}

#[test]
fn nothing_happens_without_effects() {
    let grey = flat([90; 3]);
    assert_eq!(applied(&grey, &[]), grey);
    let empty = applied(&RgbaImage::new(0, 4), &[Effect::Glow(50), Effect::SoftFocus(50)]);
    assert_eq!(empty.dimensions(), (0, 4));
    assert!(Filter::new(None).is_none() && Wash::new(None).is_none());
    assert!(Vignette::new(0).is_none() && Grain::new(0).is_none());
    let tiny = Spot::new(0.5, 0.5, 0.0001);
    let colour = RgbaImage::from_pixel(1, 1, Rgba([200, 90, 40, 255]));
    assert_eq!(applied(&colour, &[Effect::Focal(tiny)]), colour, "a circle under a pixel");
}

#[test]
fn wide_blurs_are_read_back_smoothly_at_any_size() {
    let small = Tile::filled((Part::all((30, 20)), (30, 20)), false, |_, row| {
        row.into_iter().zip([70.0, 80.0, 90.0, 255.0]).for_each(|(line, level)| line.fill(level));
    });
    let mut tile = Tile::filled((Part::all((120, 80)), (120, 80)), false, |_, _| {});
    blurred(&small, 3.0).over(&mut tile, |_, _, soft| soft);
    for (plane, level) in tile.rgb.iter().zip([70.0, 80.0, 90.0]) {
        assert!(plane.iter().all(|read| (read - level).abs() < 1e-3), "even stays even");
    }
}
