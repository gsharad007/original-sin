//! Behaviour scenarios: runs each scenario in features/ against the crate.

use cucumber::{World, given, then, when};
use image::imageops::FilterType;
use image::{Rgb, RgbImage};
use sin_model::{middle_square, planes};

#[derive(Debug, Default, World)]
struct Pictures {
    picture: RgbImage,
    laid: Vec<f32>,
    square: Option<RgbImage>,
}

#[given(expr = "a picture {int} wide and {int} tall, red on its right half")]
fn a_picture(world: &mut Pictures, width: u32, height: u32) {
    world.picture =
        RgbImage::from_fn(width, height, |x, _| Rgb([u8::from(x >= width / 2) * 255, 0, 0]));
}

#[when(expr = "it is laid out as planes {int} wide")]
fn laid_out(world: &mut Pictures, side: usize) {
    world.laid = planes(&world.picture, side, |pixel| pixel.map(f32::from));
}

#[when(expr = "its middle square {int} wide is cut out")]
fn cut_out(world: &mut Pictures, side: u32) {
    world.square = middle_square(&world.picture, (side, side), FilterType::Triangle);
}

#[then(expr = "there are {int} numbers, red first")]
fn numbers(world: &mut Pictures, count: usize) {
    let laid = std::mem::take(&mut world.laid);
    assert_eq!(laid.len(), count, "three planes");
    assert!(laid.iter().take(count / 3).any(|&value| value > 0.0), "red comes first");
}

#[then("the square is red on its right half only")]
fn red_right(world: &mut Pictures) {
    let ends = |square: RgbImage| {
        (square.get_pixel(0, 0).0[0], square.get_pixel(square.width() - 1, 0).0[0])
    };
    let ends = world.square.take().map(ends);
    assert!(ends.is_some_and(|(left, right)| left < 10 && right > 245), "{ends:?}");
}

fn main() {
    futures::executor::block_on(Pictures::cucumber().fail_on_skipped().run_and_exit("features"));
}
