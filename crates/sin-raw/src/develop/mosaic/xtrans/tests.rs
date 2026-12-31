use super::*;
use crate::develop::tests::pixels;
use crate::filter::tests::XTRANS;

const SIZE: usize = 24;

/// A scene seen through the filter, and filled in.
fn developed(scene: impl Fn(usize, usize) -> [f32; 3]) -> Vec<[f32; 3]> {
    let pattern = Pattern::XTrans(XTRANS);
    let reading = |at: usize| {
        let (x, y) = (at % SIZE, at / SIZE);
        scene(x, y)[pattern.colour(x, y)]
    };
    let light: Vec<f32> = (0..SIZE * SIZE).map(reading).collect();
    pixels(&filled(Mosaic { width: SIZE, height: SIZE, pattern, light }))
}

/// The largest difference from the scene, three places in from the edges.
fn miss(made: &[[f32; 3]], scene: impl Fn(usize, usize) -> [f32; 3]) -> f32 {
    let inside = 3..SIZE - 3;
    let within = inside.clone().flat_map(|y| inside.clone().map(move |x| (x, y)));
    let apart = within.flat_map(|(x, y)| {
        made[y * SIZE + x].into_iter().zip(scene(x, y)).map(|(own, wanted)| (own - wanted).abs())
    });
    apart.fold(0.0, f32::max)
}

fn small(value: usize) -> f32 {
    f32::from(u8::try_from(value).unwrap_or(u8::MAX))
}

#[test]
fn one_colour_everywhere_is_filled_in_exactly() {
    let scene = |_, _| [0.3, 0.5, 0.1];
    assert!(miss(&developed(scene), scene) < 1e-6);
}

#[test]
fn a_slope_is_filled_in_closely() {
    let level = |x: usize, y: usize| small(x).mul_add(0.01, small(y).mul_add(0.015, 0.1));
    let scene = |x, y| [level(x, y), level(x, y) + 0.1, level(x, y) + 0.05];
    let miss = miss(&developed(scene), scene);
    assert!(miss < 0.006, "{miss}");
}

#[test]
fn a_sharp_edge_stays_sharp_and_free_of_colour() {
    let across = |x: usize, _: usize| [if x < SIZE / 2 { 0.1 } else { 0.6 }; 3];
    let down = |_: usize, y: usize| [if y < SIZE / 2 { 0.1 } else { 0.6 }; 3];
    let missed = [miss(&developed(across), across), miss(&developed(down), down)];
    assert!(missed.iter().all(|&miss| miss < 0.05), "{missed:?}");
}

#[test]
fn a_colour_keeps_to_its_side_of_an_edge() {
    let scene = |x: usize, _: usize| if x < SIZE / 2 { [0.5, 0.1, 0.1] } else { [0.1, 0.5, 0.3] };
    let made = developed(scene);
    let two_in = |x: usize| made[12 * SIZE + x];
    let near =
        |made: [f32; 3], was: [f32; 3]| made.iter().zip(was).all(|(a, b)| (a - b).abs() < 0.05);
    assert!(near(two_in(SIZE / 2 - 3), [0.5, 0.1, 0.1]), "{:?}", two_in(SIZE / 2 - 3));
    assert!(near(two_in(SIZE / 2 + 2), [0.1, 0.5, 0.3]), "{:?}", two_in(SIZE / 2 + 2));
}

#[test]
fn all_but_the_ends_of_a_row_are_worked_on_many_at_once() {
    let shared = |width: usize| {
        let (many, single) = shares(width);
        (many.collect::<Vec<_>>(), single.collect::<Vec<_>>())
    };
    assert_eq!(shared(37), (vec![2, 18], vec![0, 1, 34, 35, 36]));
    assert_eq!(shared(19), (vec![], (0..19).collect()));
    assert_eq!(shared(1), (vec![], vec![0]));
}

#[test]
fn many_pixels_at_once_come_out_as_one_by_one() {
    let mut state = 7_u32;
    let mut reading = |_| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        small(usize::from(state.to_be_bytes()[0])) / 255.0
    };
    let (width, height) = (45, 17);
    let light: Vec<f32> = (0..width * height).map(&mut reading).collect();
    let mosaic =
        || Mosaic { width, height, pattern: Pattern::XTrans(XTRANS), light: light.clone() };
    let one_by_one = Filling {
        green: Green::of(&mosaic()),
        near: near_colours(&mosaic().pattern),
        sees: [vec![], vec![]],
        mosaic: mosaic(),
    };
    for (at, pixel) in pixels(&filled(mosaic())).into_iter().enumerate() {
        let place = (at % width, at / width);
        assert_eq!(pixel, one_by_one.pixel(place), "{place:?}");
    }
}
