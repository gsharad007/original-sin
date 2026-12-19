use image::imageops;

use super::squares::solve;
use super::*;
use crate::scene::{LONG, WIDE, look, readings};

const RGGB: [[u8; 2]; 2] = [[0, 1], [1, 2]];

fn sensor(black: f64) -> Readings {
    Readings::new((WIDE, LONG), RGGB, readings(RGGB, (black, 4095.0), 0)).expect("readings")
}

fn whole() -> Region {
    Region { left: 0, top: 0, width: WIDE, height: LONG }
}

#[test]
fn the_jpeg_lies_in_the_middle_of_the_sensor() {
    let region = |look| Region::of(100, 60, look);
    let at = |left, top, width, height| Some(Region { left, top, width, height });
    assert_eq!(region((50, 30)), at(0, 0, 100, 60), "the same shape, smaller");
    assert_eq!(region((98, 60)), at(1, 0, 98, 60), "nearly as big: exactly its size");
    assert_eq!(region((30, 30)), at(20, 0, 60, 60), "squarer: cut at the sides");
    assert_eq!(region((100, 20)), at(0, 20, 100, 20), "wider: cut at top and bottom");
    assert_eq!(region((0, 30)), None);
    assert_eq!(Region::of(0, 60, (50, 30)), None);
}

#[test]
fn a_fit_to_the_cameras_jpeg_takes_in_its_white_balance() {
    let fitted = fit(&sensor(0.0), whole(), &look(), ([0.0; 3], true), 4095.0).expect("fits");
    // WHY: the light was half as red and three quarters as blue as white
    let expected = [1.0 / 0.55, 1.0, 1.0 / 0.75];
    let near = fitted
        .colour
        .balance
        .iter()
        .zip(expected)
        .all(|(&a, b)| (f64::from(a) - b).abs() < 0.08 * b);
    assert!(near, "{:?}", fitted.colour.balance);
    assert_eq!(fitted.black, [0.0; 3]);
    assert!(fitted.colour.tone.windows(2).all(|pair| pair[0] <= pair[1]), "the curve rises");
    assert_eq!(fitted.colour.tone.last(), Some(&65_535), "full light is white");
}

#[test]
fn a_black_level_that_is_off_is_found() {
    let fitted = fit(&sensor(300.0), whole(), &look(), ([0.0; 3], false), 4095.0).expect("fits");
    // WHY: the tone curve takes up some of what is left, so the black need not be exact
    assert!(
        fitted.black.iter().all(|&black| (200.0..340.0).contains(&black)),
        "{:?}",
        fitted.black
    );
    let trusted = fit(&sensor(300.0), whole(), &look(), ([300.0; 3], true), 4095.0).expect("fits");
    assert_eq!(trusted.black, [300.0; 3], "a black level the file gives is kept");
}

#[test]
fn a_jpeg_of_something_else_or_too_small_is_refused() {
    let turned = imageops::rotate180(&look());
    assert!(fit(&sensor(0.0), whole(), &turned, ([0.0; 3], true), 4095.0).is_none());
    let tiny = imageops::thumbnail(&look(), 16, 12);
    assert!(fit(&sensor(0.0), whole(), &tiny, ([0.0; 3], true), 4095.0).is_none());
    let flat = RgbImage::from_pixel(64, 48, image::Rgb([128, 128, 128]));
    assert!(fit(&sensor(0.0), whole(), &flat, ([0.0; 3], true), 4095.0).is_none());
}

#[test]
fn curves_are_followed_both_ways_and_held_past_their_ends() {
    let knots = [(0.0, 0.0), (0.5, 0.8), (1.0, 1.0)];
    assert!((along(&knots, 0.25, false) - 0.4).abs() < 1e-12);
    assert!((along(&knots, 0.4, true) - 0.25).abs() < 1e-12);
    assert!((along(&knots, 2.0, false) - 1.0).abs() < 1e-12);
    assert!((along(&knots, -1.0, false)).abs() < 1e-12);
    assert!((along(&[], 0.3, false) - 0.3).abs() < 1e-12);
}

#[test]
fn small_systems_are_solved_and_measures_compared() {
    let system = [[2.0, 1.0, 0.0, 0.0], [1.0, 3.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]];
    let answer = solve(system, [5.0, 10.0, 2.0, 0.0], 3).expect("an answer");
    assert!((answer[0] - 1.0).abs() < 1e-12 && (answer[1] - 3.0).abs() < 1e-12);
    assert!(solve([[0.0; 4]; 4], [1.0; 4], 3).is_none());
    let rising: Vec<(f64, f64)> = (0..10).map(|i| (f64::from(i), f64::from(i) * 2.0)).collect();
    assert!((correlation(&rising) - 1.0).abs() < 1e-12);
    let falling: Vec<(f64, f64)> = rising.iter().map(|&(a, b)| (a, -b)).collect();
    assert!((correlation(&falling) + 1.0).abs() < 1e-12);
    assert!((linear(0.5) - 0.214).abs() < 0.001);
}
