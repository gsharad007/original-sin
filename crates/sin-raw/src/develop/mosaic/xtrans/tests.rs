use super::*;
use crate::develop::Planes;
use crate::filter::tests::XTRANS;

const SIZE: usize = 24;

/// A scene seen through the filter, and filled in.
fn developed(scene: impl Fn(usize, usize) -> [f32; 3]) -> Planes {
    let pattern = Pattern::XTrans(XTRANS);
    let reading = |at: usize| {
        let (x, y) = (at % SIZE, at / SIZE);
        scene(x, y)[pattern.colour(x, y)]
    };
    let light: Vec<f32> = (0..SIZE * SIZE).map(reading).collect();
    let mosaic = Mosaic { width: SIZE, height: SIZE, pattern, light: &light };
    Planes { width: SIZE, height: SIZE, rgb: filled(&mosaic) }
}

/// The largest difference from the scene, three places in from the edges.
fn miss(planes: &Planes, scene: impl Fn(usize, usize) -> [f32; 3]) -> f32 {
    let inside = 3..SIZE - 3;
    let within = inside.clone().flat_map(|y| inside.clone().map(move |x| (x, y)));
    let apart = within.flat_map(|(x, y)| {
        let made = planes.rgb.as_chunks::<3>().0[y * SIZE + x];
        made.into_iter().zip(scene(x, y)).map(|(own, wanted)| (own - wanted).abs())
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
    let two_in = |x: usize| made.rgb.as_chunks::<3>().0[12 * SIZE + x];
    let near =
        |made: [f32; 3], was: [f32; 3]| made.iter().zip(was).all(|(a, b)| (a - b).abs() < 0.05);
    assert!(near(two_in(SIZE / 2 - 3), [0.5, 0.1, 0.1]), "{:?}", two_in(SIZE / 2 - 3));
    assert!(near(two_in(SIZE / 2 + 2), [0.1, 0.5, 0.3]), "{:?}", two_in(SIZE / 2 + 2));
}
