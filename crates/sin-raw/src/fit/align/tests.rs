use super::*;
use image::Rgb;
use sin_cast::SaturatingFrom;

const SIZE: (u32, u32) = (384, 288);
/// A cell's side.
const SIDE: u32 = 8;

/// A picture of soft blots, no two places alike.
fn blots() -> RgbImage {
    RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let wave = (x / 17.0).sin().mul_add((y / 13.0).cos(), (x * y / 9000.0).sin());
        Rgb([u8::saturating_from(wave.mul_add(50.0, 128.0)); 3])
    })
}

fn cells(across: u32) -> Vec<Cell> {
    let span = |at: u32| (at * SIDE, (at + 1) * SIDE);
    let down = SIZE.1 / SIDE;
    (0..down).flat_map(|y| (0..across).map(move |x| (span(x), span(y)))).collect()
}

/// What the sensor sees where the camera straightened its JPEG by `bend`:
/// for each cell, light whose root is how bright the JPEG is where the
/// cell lies there.
fn patches(look: &RgbImage, cells: &[Cell], bend: Bend) -> Vec<Patch> {
    let sums = Sums::of(look);
    let level = |&cell: &Cell| bend.moved(cell, SIZE).map_or(0.0, |cell| sums.mean(cell));
    let patch = |cell: &Cell| Patch { raw: [level(cell).powi(2); 3], ..Patch::default() };
    cells.iter().map(patch).collect()
}

#[test]
fn a_straightened_jpeg_is_laid_over_the_sensor_again() {
    let (look, cells) = (blots(), cells(SIZE.0 / SIDE));
    for bend in [Bend { size: 0.03, bend: -0.07 }, Bend { size: -0.045, bend: 0.03 }] {
        let found = found(&patches(&look, &cells, bend), &cells, &look);
        let far = |cell: &Cell| -> Option<u32> {
            let (made, was) = (found.moved(*cell, SIZE)?, bend.moved(*cell, SIZE)?);
            Some(made.0.0.abs_diff(was.0.0).max(made.1.0.abs_diff(was.1.0)))
        };
        let far = cells.iter().filter_map(far).max();
        assert!(far.is_some_and(|far| far <= 1), "{bend:?} {found:?} {far:?}");
    }
}

#[test]
fn a_jpeg_that_lies_straight_stays_so() {
    let (look, cells) = (blots(), cells(SIZE.0 / SIDE));
    let straight = Bend::default();
    assert_eq!(found(&patches(&look, &cells, straight), &cells, &look), straight);
}

#[test]
fn too_few_patches_say_nothing() {
    let (look, few) = (blots(), cells(20));
    let bent = patches(&look, &few, Bend { size: 0.03, bend: -0.07 });
    assert_eq!(found(&bent, &few, &look), Bend::default());
}

#[test]
fn a_cell_moves_out_from_the_middle_and_more_so_in_the_corners() {
    let moved = |bend: Bend, cell: Cell| bend.moved(cell, SIZE);
    let grown = Bend { size: 0.1, bend: 0.0 };
    assert_eq!(
        moved(grown, ((188, 196), (140, 148))),
        Some(((188, 196), (140, 148))),
        "the middle"
    );
    assert_eq!(moved(grown, ((288, 296), (140, 148))), Some(((298, 306), (140, 148))));
    assert_eq!(moved(grown, ((0, 8), (0, 8))), None, "past the edge");
    let bent = Bend { size: 0.0, bend: -0.1 };
    let (near, far) =
        (moved(bent, ((284, 292), (140, 148))), moved(bent, ((376, 384), (280, 288))));
    assert_eq!((near, far), (Some(((282, 290), (140, 148))), Some(((358, 366), (267, 275)))));
}

#[test]
fn a_parts_mean_is_that_of_its_pixels() {
    let look = blots();
    let pixels = (10..14).flat_map(|y| (3..9).map(move |x| (x, y)));
    let sum: u32 = pixels.map(|(x, y)| u32::from(look.get_pixel(x, y)[1])).sum();
    assert!((Sums::of(&look).mean(((3, 9), (10, 14))) - f64::from(sum) / 24.0).abs() < 1e-9);
}
